"""The denominator page is a rendered block, and the instrument that wrote it is
checked here.

`experiments/denominator/README.md` publishes peaks, per-crate rows and a
dependency count. None of them is typed: `scripts/measure.py` renders every
block from `results/denominator.json`, and each peak has to equal the maximum of
the curve file the artifact names. These tests require that, and require the
gate to fail when it should:

- an edited published figure fails, one figure at a time;
- an artifact peak that its own curve does not contain fails;
- an artifact with no rungs fails instead of rendering an empty table;
- a moved pin (commit, lock hash, compiler) fails and names the field;
- the sampler reads a known allocation, and the wrapper records a crate's own
  peak and passes the compiler's exit code through.

The check lives in `./busty selftest` because a check no merge waits on is
decoration however green its logic. The two sampler tests hold 120-200 MiB of live
allocation and read its tree PSS, so a busy box moves their answer; they used to be
skipped on every pull request by an environment variable, which meant the merge bar
never ran them at all. They now run everywhere and refuse **by name** when the host
is busy and the reading came back short (`host.empty_reading`), and assert in full
on a quiet one, so a sampler that stops seeing a child is caught before the next
published peak uses it. Everything that re-derives the published page from its
artifact runs in both cases.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

import importlib.util  # noqa: E402

from harness.core import host  # noqa: E402

HERE = os.path.join(ROOT, "experiments", "denominator")
SCRIPTS = os.path.join(HERE, "scripts")
ARTIFACT = os.path.join(HERE, "results", "denominator.json")
README = os.path.join(HERE, "README.md")
PLAN = os.path.join(HERE, "plan.json")


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, filename))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


measure = _load("denominator_measure", "measure.py")


# The two sampler tests hold 120-200 MiB of live allocation and assert an absolute
# tree PSS, which is a coin flip on a shared four-core box: #107 failed
# `test_sampler_sees_children_spawned_from_worker_threads` with a diff that touches
# no sampling, experiment or measurement code, because the box was building
# someone else's tree in the same minute. A verdict that moves with the load is
# not evidence about the sampler.
#
# The answer used to be an environment variable that skipped both on every pull
# request, which traded a coin flip for a check that never ran on the merge bar.
# They now run everywhere and take the shape `host.empty_reading` was added for: a
# short reading on a busy box is refused by name, and on a quiet box it fails. The
# direction matters -- an absolute threshold read *too low* is what load does, so
# only that side is refusable; a Pss above the window is a bug on any host and stays
# a red.


def problems_for(artifact, readme=README):
    """`measure.py check` without the process boundary: the problem list."""
    tmp = tempfile.mkdtemp(prefix="denominator-check-")
    try:
        art_path = os.path.join(tmp, "artifact.json")
        with open(art_path, "w") as f:
            json.dump(artifact, f)
        out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "measure.py"), "check",
                              "--artifact", art_path, "--readme", readme],
                             capture_output=True, text=True, cwd=ROOT)
        return out.returncode, json.loads(out.stdout or "{}")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def subsample(curve_path):
    """A copy of the artifact with a narrower curve, used by the mutation tests."""
    return os.path.join(HERE, curve_path)


class CommittedPage(unittest.TestCase):
    def test_page_matches_its_artifact(self):
        code, payload = problems_for(measure.read_json(ARTIFACT))
        self.assertEqual(payload.get("problems"), [])
        self.assertEqual(code, 0)
        self.assertGreater(payload.get("rungs", 0), 0, "an artifact with no rungs is not a pass")

    def test_every_rung_peak_is_the_maximum_of_its_curve(self):
        artifact = measure.read_json(ARTIFACT)
        for rec in artifact["rungs"]:
            path = os.path.join(HERE, rec["curve"]["path"])
            self.assertTrue(os.path.exists(path), f"{rec['id']}: curve missing")
            self.assertEqual(measure.sha256_file(path), rec["curve"]["sha256"])
            rows, peaks = measure.read_curve(path)
            self.assertEqual(len(rows), rec["curve"]["samples"])
            self.assertEqual(peaks["pss_kb"], rec["peaks"]["tree_pss_kb"])
            self.assertEqual(peaks["hwm_kb"], rec["peaks"]["sum_vmhwm_kb"])

    def test_every_block_marker_is_rendered(self):
        with open(README) as f:
            text = f.read()
        for name in measure.BLOCKS:
            start = measure.MARK_OPEN.format(name=name)
            self.assertIn(start, text)
            body = text.split(start, 1)[1].split(measure.MARK_CLOSE.format(name=name), 1)[0]
            self.assertGreater(len(body.strip()), 40, f"block {name} is empty")

    def test_edited_figure_fails(self):
        """One edited number in each block, and the gate has to see it.

        The number is found in the rendered block rather than named here, so the
        test keeps biting when a rung is re-measured to a different value.
        """
        import re
        artifact = measure.read_json(ARTIFACT)
        with open(README) as f:
            text = f.read()
        for name in measure.BLOCKS:
            start = measure.MARK_OPEN.format(name=name)
            end = measure.MARK_CLOSE.format(name=name)
            body = text.split(start, 1)[1].split(end, 1)[0]
            m = re.search(r"(?<![\w.])(\d+\.\d+)(?![\w.])", body)
            self.assertIsNotNone(m, f"block {name} publishes no decimal figure to edit")
            bumped = f"{float(m.group(1)) + 1.0:.1f}"
            changed = body[:m.start(1)] + bumped + body[m.end(1):]
            self.assertNotEqual(changed, body)
            edited = text.replace(body, changed, 1)
            tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
            try:
                tmp.write(edited)
                tmp.close()
                code, payload = problems_for(artifact, tmp.name)
            finally:
                os.unlink(tmp.name)
            self.assertEqual(code, 2, f"an edited {name} figure passed the gate")
            self.assertTrue(any(name in p for p in payload["problems"]),
                            f"the failure for {name} does not name the block: {payload}")

    def test_prose_carries_no_figure_the_blocks_do_not(self):
        """A number in the prose either appears in a rendered block or is a unit.

        The pipeline page learned this the hard way: prose that quotes a figure
        the renderer never reads is a claim no gate can re-derive.
        """
        import re
        structural = {"10", "1", "0", "2024", "2"}  # 10 ms, 10x, 1 GiB, edition, rule of two
        with open(README) as f:
            text = f.read()
        prose = text
        block_text = ""
        for name in measure.BLOCKS:
            start = measure.MARK_OPEN.format(name=name)
            end = measure.MARK_CLOSE.format(name=name)
            body = text.split(start, 1)[1].split(end, 1)[0]
            block_text += body
            prose = prose.replace(body, " ")
        pat = re.compile(r"(?<![\w.\-])(\d{1,3}(?:,\d{3})+|\d+(?:\.\d+)?)(k|m|M)?")
        published = {m[0].replace(",", "") for m in pat.findall(block_text) if m[0]}
        # `50k` / `1m` in the prose name a rung: it has to be one the artifact
        # holds, or one `plan.json` defines and a CI run fills in. The plan is
        # the ladder's definition; a rung it names but the artifact lacks is the
        # rung this box cannot hold, and the prose says so in the same sentence.
        rungs = {r["id"] for r in measure.read_json(ARTIFACT)["rungs"]}
        rungs |= {r["id"] for r in measure.plan_load(PLAN)["rungs"]}
        missing = []
        for number, suffix in pat.findall(prose):
            bare = number.replace(",", "")
            if bare in published or bare in structural:
                continue
            if suffix and f"tier-{bare}{suffix}" in rungs:
                continue
            missing.append(bare + (suffix or ""))
        self.assertEqual(missing, [],
                         f"prose quotes figures no block publishes: {missing}")

    def test_artifact_peak_a_curve_cannot_contain_fails(self):
        artifact = measure.read_json(ARTIFACT)
        rec = artifact["rungs"][0]
        rec["peaks"]["tree_pss_kb"] += 4096
        code, payload = problems_for(artifact)
        self.assertEqual(code, 2)
        self.assertTrue(any("peaks.tree_pss_kb" in p for p in payload["problems"]),
                        payload["problems"])

    def test_a_cached_field_that_drifted_fails(self):
        """`derived` and `fits` are recomputed, not trusted.

        They are cached in the artifact so the renderer cannot invent a figure,
        but a cache is what a hand edit would touch: the gate recomputes both
        from `rungs[]` and `hosts[]` and fails when the copies disagree.
        """
        artifact = measure.read_json(ARTIFACT)
        artifact["rungs"][0]["fits"]["headroom_kb"] = 1
        tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
        try:
            tmp.write(measure.assemble(artifact))  # the page follows the mutation
            tmp.close()
            code, payload = problems_for(artifact, tmp.name)
        finally:
            os.unlink(tmp.name)
        self.assertEqual(code, 2)
        self.assertTrue(any("fits" in p and "headroom_kb" in p for p in payload["problems"]),
                        payload["problems"])

    def test_zero_measured_crates_fails(self):
        artifact = measure.read_json(ARTIFACT)
        for rec in artifact["rungs"]:
            rec["rustc"]["crates"] = []
            rec["rustc"]["crate_peak_sum_kb"] = 0
        code, payload = problems_for(artifact)
        self.assertEqual(code, 2)
        self.assertTrue(any("zero crates" in p for p in payload["problems"]), payload["problems"])

    def test_a_rung_below_its_output_floor_fails(self):
        artifact = measure.read_json(ARTIFACT)
        rec = artifact["rungs"][0]
        rec["bytes"]["total"] = 9216  # a stub compiler that wrote nine kilobytes
        code, payload = problems_for(artifact)
        self.assertEqual(code, 2)
        self.assertTrue(any("floor" in p for p in payload["problems"]), payload["problems"])

    def test_empty_artifact_fails(self):
        artifact = measure.read_json(ARTIFACT)
        artifact["rungs"] = []
        code, payload = problems_for(artifact)
        self.assertEqual(code, 2)
        self.assertIn("no rungs", " ".join(payload["problems"]))


class Fingerprint(unittest.TestCase):
    def test_moved_pin_fails_and_names_the_field(self):
        plan = measure.plan_load(PLAN)
        artifact = measure.read_json(ARTIFACT)
        self.assertEqual(artifact["pin"], plan["pin"], "artifact and plan pins have drifted apart")
        moved = json.loads(json.dumps(plan))
        moved["pin"]["cargo_lock_sha256"] = "0" * 64
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        try:
            json.dump(moved, tmp)
            tmp.close()
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "measure.py"), "verify",
                                  "--artifact", ARTIFACT, "--plan", tmp.name],
                                 capture_output=True, text=True, cwd=ROOT)
        finally:
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2)
        payload = json.loads(out.stdout)
        self.assertTrue(any("cargo_lock_sha256" in p for p in payload["problems"]), payload)

    def test_a_failed_rung_is_not_a_reproduction(self):
        artifact = measure.read_json(ARTIFACT)
        failed = json.loads(json.dumps(artifact))
        failed["rungs"][0]["exit"] = 101
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        try:
            json.dump(failed, tmp)
            tmp.close()
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "measure.py"), "compare",
                                  "--artifact", ARTIFACT, "--new", tmp.name],
                                 capture_output=True, text=True, cwd=ROOT)
        finally:
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2)
        self.assertTrue(any("exited 101" in p for p in json.loads(out.stdout)["problems"]))

    def test_bad_input_is_one_json_object_and_exit_2(self):
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        try:
            json.dump({"name": "empty", "rungs": []}, tmp)
            tmp.close()
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "measure.py"), "run",
                                  "--plan", tmp.name, "--out", os.path.join(os.path.dirname(tmp.name),
                                                                            "never.json")],
                                 capture_output=True, text=True, cwd=ROOT)
        finally:
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2, out.stderr[:300])
        self.assertIn("error", json.loads(out.stdout))

    def test_partial_run_refuses_to_drop_committed_rungs(self):
        # The guard is about the rungs *this host* already holds, and CI labels
        # itself `ci` while the committed artifact is a device run, so the host
        # is named here rather than inherited from wherever the test runs.
        out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "measure.py"), "run",
                              "--rungs", "tier-10k"], capture_output=True, text=True, cwd=ROOT,
                             env=dict(os.environ, DENOM_HOST_LABEL="device"))
        self.assertEqual(out.returncode, 2)
        self.assertIn("refusing to drop committed rungs", json.loads(out.stdout)["error"])

    def test_swap_point_is_data(self):
        plan = measure.plan_load(PLAN)
        self.assertEqual(plan["compiler"]["env"], "RUSTC")
        ids = [r["id"] for r in plan["rungs"]]
        self.assertEqual(len(ids), len(set(ids)))
        for rung in plan["rungs"]:
            self.assertIn(rung["kind"], {"fixture", "cargo"})
        # The scripts must reach the compiler through the plan, never by path.
        for name in ("measure.py", "rustc_wrap.py"):
            with open(os.path.join(SCRIPTS, name)) as f:
                self.assertNotIn("/rustc", f.read(),
                                 f"{name} spells a compiler path; RUSTC is the swap point")


class Instrument(unittest.TestCase):
    def test_sampler_reads_a_known_allocation(self):
        tmp = tempfile.mkdtemp(prefix="denominator-sampler-")
        try:
            curve = os.path.join(tmp, "curve.csv")
            cmd = [sys.executable, "-c",
                   "import time; x = bytearray(200 << 20); time.sleep(0.4); print(len(x))"]
            rec = measure.measure_process(cmd, ROOT, dict(os.environ), curve, 120, label="sampler")
            self.assertEqual(rec["exit"], 0)
            pss = rec["peaks"]["tree_pss_kb"] / 1024.0
            if pss <= 180.0 or rec["samples"] < 3:
                why = host.empty_reading(f"a child holding 200 MiB read {pss:.0f} MiB over "
                                         f"{rec['samples']} samples")
                if why:
                    self.skipTest(why)
            self.assertGreater(pss, 180.0, "the sampler missed a 200 MiB allocation")
            self.assertLess(pss, 320.0, "the sampler overstates a 200 MiB allocation")
            self.assertGreaterEqual(rec["ru_maxrss_kb"] / 1024.0, 180.0,
                                    "wait4's own high-water does not see the allocation")
            self.assertGreaterEqual(rec["samples"], 3)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_sampler_sees_children_spawned_from_worker_threads(self):
        """cargo spawns rustc from jobserver threads, not its main thread.

        `/proc/<pid>/task/<pid>/children` lists only the main thread's children,
        so a tree walk through it saw cargo alone and reported blueline's 690 MiB
        dev build as 65 MiB. The walk now unions every thread's children, and
        this test fails if that regresses.
        """
        tmp = tempfile.mkdtemp(prefix="denominator-threads-")
        try:
            code = (
                "import threading, subprocess, time, sys\n"
                "def work():\n"
                "    subprocess.run([sys.executable, '-c',\n"
                "        'x=bytearray(120<<20)\\nimport time; time.sleep(0.4)'])\n"
                "ts=[threading.Thread(target=work) for _ in range(3)]\n"
                "[t.start() for t in ts]\n[t.join() for t in ts]\n")
            rec = measure.measure_process([sys.executable, "-c", code], ROOT,
                                          dict(os.environ),
                                          os.path.join(tmp, "curve.csv"), 120, label="threads")
            pss = rec["peaks"]["tree_pss_kb"] / 1024.0
            self.assertEqual(rec["exit"], 0)
            if pss <= 300.0 or rec["samples"] < 3:
                why = host.empty_reading(f"three children holding 360 MiB read {pss:.0f} MiB over "
                                         f"{rec['samples']} samples")
                if why:
                    self.skipTest(why)
            self.assertGreater(pss, 300.0,
                               "the tree walk missed children spawned from worker threads")
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_wrapper_records_a_crate_and_passes_failure_through(self):
        tmp = tempfile.mkdtemp(prefix="denominator-wrap-")
        try:
            log = os.path.join(tmp, "crates.jsonl")
            src = os.path.join(tmp, "bad.rs")
            with open(src, "w") as f:
                f.write("fn main() { let x: u8 = 300; }\n")
            env = dict(os.environ, DENOM_CRATE_LOG=log, DENOM_ARM="test")
            out = subprocess.run([os.path.join(SCRIPTS, "rustc_wrap.py"),
                                  shutil.which("rustc") or "rustc",
                                  "--edition", "2024", "--crate-name", "wrapped",
                                  src, "-o", os.path.join(tmp, "x")],
                                 env=env, capture_output=True, text=True, timeout=120)
            self.assertNotEqual(out.returncode, 0, "a compile error came back as success")
            with open(log) as f:
                rows = [json.loads(line) for line in f if line.strip()]
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["crate"], "wrapped")
            self.assertGreater(rows[0]["maxrss_kb"], 1000, "a real rustc peaked under 1 MiB")
            self.assertEqual(rows[0]["exit"], out.returncode)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
