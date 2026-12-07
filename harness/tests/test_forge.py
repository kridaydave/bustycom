"""The forge page is a rendered block, and the instrument that wrote it is checked here.

`experiments/forge/README.md` publishes a pinned install, the ladder's two peaks per
rung, the codegen decomposition and the competitor claims this ladder can check. None
of those figures is typed: `scripts/forge_measure.py` renders every block from
`results/forge.json`, `results/phases.json` and `results/hello.json`, and `check`
re-derives them. These tests require that, and require the gate to fail when it should:

- an edited published figure fails, one figure at a time, in every block;
- a run that measured nothing cannot pass a gate that says it must;
- a decimal in the prose that no block holds fails;
- an artifact with no rungs, or a rung missing an arm, fails;
- two arms that compiled different sources, ran different flags or ran different
  rustc versions fail;
- a peak that is not its own curve's maximum fails;
- an install that is not `pin.json`'s fails;
- the wrapper adds exactly one flag and refuses without a backend.

The check lives in `./busty selftest` because a check no merge waits on is
decoration however green its logic.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

import importlib.util  # noqa: E402

HERE = os.path.join(ROOT, "experiments", "forge")
SCRIPTS = os.path.join(HERE, "scripts")
ARTIFACT = os.path.join(HERE, "results", "forge.json")
PHASES = os.path.join(HERE, "results", "phases.json")
README = os.path.join(HERE, "README.md")
PIN = os.path.join(HERE, "pin.json")
WRAPPER = os.path.join(SCRIPTS, "forge_rustc.sh")


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, filename))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


forge = _load("forge_measure_under_test", "forge_measure.py")


def artifact():
    return forge.read_json(ARTIFACT)


def phases():
    return forge.read_json(PHASES)


class CommittedPage(unittest.TestCase):
    def test_page_matches_its_artifacts(self):
        problems = forge.problems_for(artifact(), phases(), README)
        self.assertEqual(problems, [])
        self.assertGreater(len(artifact().get("rungs") or []), 0,
                           "an artifact with no rungs is not a pass")

    def test_every_rung_peak_is_the_maximum_of_its_curve(self):
        for rung in artifact()["rungs"]:
            for arm, rec in rung["arms"].items():
                path = os.path.join(forge.DENOMINATOR_DIR, rec["curve"]["path"])
                self.assertTrue(os.path.exists(path), f"{rung['id']}/{arm}: curve missing")
                self.assertEqual(forge.sha256_file(path), rec["curve"]["sha256"])
                peaks = forge.curve_peaks(path)
                self.assertEqual(peaks["pss_kb"], rec["peaks"]["tree_pss_kb"])
                self.assertEqual(peaks["hwm_kb"], rec["peaks"]["sum_vmhwm_kb"])

    def test_every_block_marker_is_rendered(self):
        with open(README) as f:
            text = f.read()
        for name in forge.BLOCKS:
            start = forge.MARK_OPEN.format(name=name)
            self.assertIn(start, text, f"no marker for block {name}")
            body = text.split(start, 1)[1].split(forge.MARK_CLOSE.format(name=name), 1)[0]
            self.assertGreater(len(body.strip()), 60, f"block {name} is empty")

    def test_edited_figure_fails(self):
        """One edited number per block, and the gate has to see it.

        The number is found in the rendered block rather than named here, so the
        test keeps biting when a rung is re-measured to a different value.
        """
        import re
        text = open(README).read()
        for name in forge.BLOCKS:
            start, end = forge.MARK_OPEN.format(name=name), forge.MARK_CLOSE.format(name=name)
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
                problems = forge.problems_for(artifact(), phases(), tmp.name)
            finally:
                os.unlink(tmp.name)
            self.assertTrue(any(name in p for p in problems),
                            f"an edited figure in block {name} passed: {problems}")


class Gates(unittest.TestCase):
    def mutate(self, fn):
        art = json.loads(json.dumps(artifact()))
        ph = json.loads(json.dumps(phases()))
        fn(art, ph)
        return forge.problems_for(art, ph, README)

    def test_empty_artifact_fails(self):
        problems = self.mutate(lambda a, p: a.update({"rungs": []}))
        self.assertTrue(any("no rungs" in p for p in problems), problems)

    def test_rung_missing_an_arm_fails(self):
        def drop(a, p):
            a["rungs"][0]["arms"].pop("forge")
        self.assertTrue(any("no forge row" in p for p in self.mutate(drop)))

    def test_arms_on_different_sources_fail(self):
        def muddle(a, p):
            a["rungs"][0]["arms"]["forge"]["source"]["sha256"] = "0" * 64
        self.assertTrue(any("different sources" in p for p in self.mutate(muddle)))

    def test_arms_on_different_flags_fail(self):
        def muddle(a, p):
            a["rungs"][0]["arms"]["forge"]["command"].append("--crate-type=rlib")
        self.assertTrue(any("different flags" in p for p in self.mutate(muddle)))

    def test_arms_on_different_rustc_fail(self):
        def muddle(a, p):
            a["rungs"][0]["arms"]["forge"]["compiler"] = {"rustc": "rustc 1.98.0"}
        self.assertTrue(any("different rustc" in p for p in self.mutate(muddle)))

    def test_a_peak_that_is_not_its_curves_maximum_fails(self):
        def bump(a, p):
            a["rungs"][0]["arms"]["rustc"]["peaks"]["tree_pss_kb"] += 4096
        self.assertTrue(any("curve's maximum" in p for p in self.mutate(bump)))

    def test_install_that_is_not_the_pin_fails(self):
        def swap(a, p):
            a["install"]["plugin_sha256"] = "f" * 64
        self.assertTrue(any("pin.json" in p for p in self.mutate(swap)))

    def test_phase_row_without_a_codegen_pair_fails(self):
        def strip(a, p):
            p["runs"][0]["codegen"].pop("rss_start_kb")
        self.assertTrue(any("no codegen_crate rss pair" in p for p in self.mutate(strip)))

    def test_phase_row_with_zero_peaks_fails(self):
        def zero(a, p):
            p["runs"][0]["nocodegen"]["peaks"]["tree_pss_kb"] = 0
        self.assertTrue(any("peak is zero" in p for p in self.mutate(zero)))

    def test_a_failed_nocodegen_rep_fails(self):
        def bust(a, p):
            p["runs"][0]["nocodegen"]["reps"][0]["exit"] = 1
        self.assertTrue(any("-Zno-codegen rep 1 exited 1" in x for x in self.mutate(bust)))

    def test_nocodegen_with_no_reps_fails(self):
        def strip(a, p):
            p["runs"][0]["nocodegen"]["reps"] = []
        self.assertTrue(any("no -Zno-codegen rep" in x for x in self.mutate(strip)))

    def test_arms_differing_only_in_output_path_pass(self):
        """The arms write under different scratch roots; that is not a flag."""
        art = artifact()
        rung = art["rungs"][0]
        for arm in ("rustc", "forge"):
            cmd = rung["arms"][arm]["command"]
            path = os.path.join("/scratch", arm, "out.rlib")
            rung["arms"][arm]["command"] = [cmd[0], cmd[1], "-o", path] + cmd[2:]
        self.assertEqual(forge.flags_of(rung["arms"]["rustc"]),
                         forge.flags_of(rung["arms"]["forge"]))

    def test_no_phase_runs_fails(self):
        self.assertTrue(any("no instrumented run" in p
                            for p in self.mutate(lambda a, p: p.update({"runs": []}))))

    def test_a_rung_without_an_arm_identity_fails(self):
        def strip(a, p):
            a["rungs"][0]["arms"]["forge"].pop("arm_identity")
        self.assertTrue(any("records no compiler identity" in x for x in self.mutate(strip)))

    def test_arms_on_different_rustc_builds_fail(self):
        def swap(a, p):
            a["rungs"][0]["arms"]["forge"]["arm_identity"]["commit"] = "0" * 40
        self.assertTrue(any("different rustc builds" in x for x in self.mutate(swap)))

    def test_a_backend_on_the_reference_arm_fails(self):
        def add(a, p):
            a["rungs"][0]["arms"]["rustc"]["arm_identity"]["plugin_sha256"] = "f" * 64
        self.assertTrue(any("rustc arm carries a codegen backend" in x for x in self.mutate(add)))

    def test_a_forge_arm_on_another_backend_fails(self):
        def swap(a, p):
            a["rungs"][0]["arms"]["forge"]["arm_identity"]["plugin_sha256"] = "f" * 64
        self.assertTrue(any("backend is not the pin" in x for x in self.mutate(swap)))

    def test_a_forge_arm_with_another_wrapper_fails(self):
        def swap(a, p):
            a["rungs"][0]["arms"]["forge"]["arm_identity"]["wrapper_sha256"] = "f" * 64
        self.assertTrue(any("wrapper that is not the one in the tree" in x
                            for x in self.mutate(swap)))

    def test_the_denominators_own_identity_field_is_not_overwritten(self):
        """`identity` is the denominator's rung identity; ours lives beside it."""
        rung = artifact()["rungs"][0]
        for arm in ("rustc", "forge"):
            self.assertIn("fingerprint", rung["arms"][arm])
            self.assertIn("arm_identity", rung["arms"][arm])
            self.assertNotIn("commit", rung["arms"][arm]["identity"])

    def test_require_new_fails_on_a_merge_that_measured_nothing(self):
        """A narrowed dispatch must not pass its gate on rows an earlier run wrote."""
        art = json.loads(json.dumps(artifact()))
        for rung in art["rungs"]:
            for rec in rung["arms"].values():
                rec.pop("measured_in_this_run", None)
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        env = dict(os.environ, GITHUB_RUN_ID="424242")
        try:
            json.dump(art, tmp)
            tmp.close()
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "forge_measure.py"),
                                  "check", "--artifact", tmp.name, "--no-readme", "--require-new"],
                                 capture_output=True, text=True, cwd=ROOT, env=env)
            # A committed artifact carries the flags of the run that wrote it, so a
            # flag alone proves nothing: without the run id the gate has no way to
            # tell this job's rows from the last one's, and it says so.
            envless = subprocess.run([sys.executable, os.path.join(SCRIPTS, "forge_measure.py"),
                                      "check", "--artifact", tmp.name, "--no-readme",
                                      "--require-new"],
                                     capture_output=True, text=True, cwd=ROOT,
                                     env={k: v for k, v in os.environ.items()
                                          if k != "GITHUB_RUN_ID"})
        finally:
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2, out.stdout)
        self.assertIn("measured no rung", out.stdout)
        self.assertEqual(envless.returncode, 2, envless.stdout)
        self.assertIn("needs GITHUB_RUN_ID", envless.stdout)

    def test_a_device_merge_does_not_overwrite_the_published_prior(self):
        """The prior file is the CI reading; a device run keeps its own artifact."""
        tmp = tempfile.mkdtemp(prefix="forge-prior-")
        try:
            art = os.path.join(tmp, "forge.json")
            pri = os.path.join(tmp, "forge-prior.json")
            open(art, "w").write('{"rungs": [{"id": "tier-10k"}]}')
            open(pri, "w").write("published")
            with mock.patch.object(forge, "ARTIFACT", art), \
                    mock.patch.object(forge, "PRIOR", pri):
                forge.save_prior("device", True, {"rungs": [{"id": "tier-10k"}]})
                self.assertEqual(open(pri).read(), "published")
                forge.save_prior("ci", True, {"rungs": [{"id": "tier-10k"}]})
                self.assertEqual(open(pri).read(), '{"rungs": [{"id": "tier-10k"}]}')
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_require_new_reports_a_mixed_artifact_without_crashing(self):
        """A merge leaves some rows with a run id and some without; the message survives it."""
        art = json.loads(json.dumps(artifact()))
        # One arm of one rung at this run's id, six rows at None: enough for `fresh`
        # to be empty and for the diagnostic to see both a string and a null.
        art["rungs"][0]["arms"]["forge"]["run_id"] = "424242"
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        try:
            json.dump(art, tmp)
            tmp.close()
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "forge_measure.py"),
                                  "check", "--artifact", tmp.name, "--no-readme", "--require-new",
                                  "--compact"],
                                 capture_output=True, text=True, cwd=ROOT,
                                 env=dict(os.environ, GITHUB_RUN_ID="424242"))
        finally:
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2, out.stdout + out.stderr)
        self.assertIn("measured no rung", out.stdout)

    def test_a_phase_run_on_a_host_the_ladder_never_measured_is_refused(self):
        ph = json.loads(json.dumps(phases()))
        ph["runs"].append(json.loads(json.dumps(ph["runs"][0])))
        ph["runs"][-1]["host"] = "device"
        problems = forge.problems_for(artifact(), ph, None)
        self.assertTrue(any("device" in p and "no grade" in p for p in problems), problems)
        rendered = forge.render_phases(ph, artifact())
        self.assertNotIn("| device |", rendered)

    def test_the_prior_is_a_saved_artifact_and_not_a_field(self):
        """The reading a run replaces is a file, and a row cannot carry its own prior."""
        src = open(os.path.join(SCRIPTS, "forge_measure.py")).read()
        self.assertIn("copyfile(ARTIFACT, PRIOR)", src)
        self.assertIn('arm_rec.pop("measured_in_this_run", None)', src,
                      "a stale run flag would let --require-new pass on nothing")
        art = json.loads(json.dumps(artifact()))
        art["rungs"][0]["arms"]["forge"]["prior"] = [{"peaks": {"tree_pss_kb": 1}}]
        problems = forge.problems_for(art, phases(), None)
        self.assertTrue(any("carries its own prior" in p for p in problems), problems)

    def test_one_row_of_self_prior_fails(self):
        """A subset re-run repeats only the rungs it re-measured; the rest are not repeats."""
        prior = json.loads(json.dumps(forge.read_json(forge.PRIOR)))
        art = json.loads(json.dumps(artifact()))
        same = art["rungs"][0]["arms"]["forge"]["peaks"]["tree_pss_kb"]
        for r in prior["rungs"]:
            for rec in r["arms"].values():
                if (r["host"], r["id"]) == (art["rungs"][0]["host"], art["rungs"][0]["id"]):
                    rec["peaks"]["tree_pss_kb"] = same
        with mock.patch.object(forge, "read_prior", lambda: prior):
            problems = forge.problems_for(art, phases(), None)
        self.assertTrue(any("never repeated" in p for p in problems), problems)

    def test_a_row_the_run_did_not_measure_is_not_a_repeat(self):
        art = json.loads(json.dumps(artifact()))
        art["rungs"][-1]["arms"]["forge"].pop("measured_in_this_run", None)
        problems = forge.problems_for(art, phases(), None)
        self.assertTrue(any("not measured by the run" in p for p in problems), problems)

    def test_a_phase_run_on_another_rustc_fails(self):
        ph = json.loads(json.dumps(phases()))
        for run in ph["runs"]:
            run["arm_identity"]["commit"] = "deadbeef0" * 4
        problems = forge.problems_for(artifact(), ph, None)
        self.assertTrue(any("not the pin" in p for p in problems), problems)

    def test_a_wrong_rung_count_in_the_prose_fails(self):
        text = open(README).read()
        tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
        try:
            tmp.write(text.replace("holds all six rungs in one session",
                                   "holds all seven rungs in one session", 1))
            tmp.close()
            problems = forge.problems_for(artifact(), phases(), tmp.name)
        finally:
            os.unlink(tmp.name)
        self.assertTrue(any("seven rungs" in p for p in problems), problems)

    def test_a_missing_arm_at_1m_still_renders_the_ledger(self):
        """The ledger's own rows are the ones the missing arm would strand."""
        art = json.loads(json.dumps(artifact()))
        for r in art["rungs"]:
            if r["id"].startswith("tier-1m"):
                r["arms"].pop("forge", None)
        rows = forge.render_ledger(art, phases())
        self.assertIn("an arm is missing from this rung", rows)
        problems = forge.problems_for(art, phases(), None)
        self.assertTrue(any("no forge row" in p for p in problems), problems)

    def test_a_prior_from_another_rustc_fails_even_without_the_new_identity(self):
        """An older artifact names its rustc in the -vV line, not in arm_identity."""
        prior = json.loads(json.dumps(forge.read_json(forge.PRIOR)))
        for r in prior["rungs"]:
            for rec in r["arms"].values():
                rec.pop("arm_identity", None)
                rec["compiler"] = {"rustc": "rustc 1.99.1 (deadbeef0 2026-10-13)"}
                rec["identity"] = {"compiler": "rustc 1.99.1 (deadbeef0 2026-10-13)"}
        with mock.patch.object(forge, "read_prior", lambda: prior):
            problems = forge.problems_for(artifact(), phases(), None)
        self.assertTrue(any("was not the pinned rustc" in p for p in problems), problems)

    def test_a_percentage_without_a_sign_or_with_digits_fails(self):
        for phrase in ("30 percent", "100 per cent", "30 pct", "30 %"):
            text = open(README).read()
            tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
            try:
                tmp.write(text.replace("repeats to within 0.5 % of itself",
                                       "repeats to within " + phrase + " of itself", 1))
                tmp.close()
                problems = forge.problems_for(artifact(), phases(), tmp.name)
            finally:
                os.unlink(tmp.name)
            self.assertTrue(any("without a decimal" in p for p in problems), (phrase, problems))

    def test_a_missing_prior_reading_fails(self):
        """A repeat row whose prior artifact has no such rung is not a repeat."""
        prior = json.loads(json.dumps(forge.read_json(forge.PRIOR)))
        prior["rungs"] = [r for r in prior["rungs"] if not r["id"].startswith("tier-1m")]
        self.assertEqual(forge.problems_for(artifact(), phases(), None), [])
        with mock.patch.object(forge, "read_prior", lambda: prior):
            problems = forge.problems_for(artifact(), phases(), None)
        self.assertTrue(any("no prior reading" in p for p in problems), problems)

    def test_the_hello_gate_runs_in_the_ci_mode(self):
        """--no-readme skips the README comparison and nothing else."""
        art = json.loads(json.dumps(artifact()))
        ph = json.loads(json.dumps(phases()))
        hello = json.loads(json.dumps(forge.read_json(os.path.join(HERE, "results", "hello.json"))))
        hello["runs"][0]["arms"]["forge"]["identity"]["plugin_sha256"] = "f" * 64
        tmp = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        backup = os.path.join(HERE, "results", "hello.json")
        try:
            json.dump(hello, tmp)
            tmp.close()
            shutil.copyfile(backup, backup + ".bak")
            shutil.copyfile(tmp.name, backup)
            out = subprocess.run([sys.executable, os.path.join(SCRIPTS, "forge_measure.py"),
                                  "check", "--no-readme"], capture_output=True, text=True, cwd=ROOT)
        finally:
            shutil.move(backup + ".bak", backup)
            os.unlink(tmp.name)
        self.assertEqual(out.returncode, 2, out.stdout)
        self.assertIn("hello: ci/forge: backend is not the pin", out.stdout)

    def test_a_worded_prose_figure_fails(self):
        text = open(README).read()
        tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
        try:
            tmp.write(text.replace("repeats to within 0.5 % of itself",
                                   "repeats to within half a percent of itself", 1))
            tmp.close()
            problems = forge.problems_for(artifact(), phases(), tmp.name)
        finally:
            os.unlink(tmp.name)
        self.assertTrue(any("in words" in p for p in problems), problems)

    def test_a_hello_row_on_a_host_the_ladder_never_measured_is_refused(self):
        hello = json.loads(json.dumps(forge.read_json(os.path.join(HERE, "results", "hello.json"))))
        hello["runs"].append(json.loads(json.dumps(hello["runs"][0])))
        hello["runs"][-1]["host"] = "device"
        problems = forge.problems_for(artifact(), phases(), None, hello)
        self.assertTrue(any("device" in p and "no grade" in p for p in problems), problems)
        self.assertEqual(forge.hello_rows(artifact(), hello), [r for r in hello["runs"][:-1]
                                                               if r["host"] == "ci"])

    def test_an_edited_ledger_row_fails(self):
        """The ledger's rows are rendered from the artifact, not typed beside it."""
        import re
        text = open(forge.LEDGER).read()
        body = text.split(forge.LEDGER_OPEN, 1)[1].split(forge.LEDGER_CLOSE, 1)[0]
        m = re.search(r"(\d+\.\d)", body)
        self.assertIsNotNone(m)
        changed = body[:m.start(1)] + f"{float(m.group(1)) + 1.0:.1f}" + body[m.end(1):]
        edited = text.replace(body, changed, 1)
        before = text
        try:
            open(forge.LEDGER, "w").write(edited)
            problems = forge.problems_for(artifact(), phases(), README)
        finally:
            open(forge.LEDGER, "w").write(before)
        self.assertTrue(any("the forge rows differ" in x for x in problems), problems)

    def test_prose_figure_no_block_holds_fails(self):
        text = open(README).read()
        tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False)
        try:
            tmp.write(text.replace("## What this means for us",
                                   "## What this means for us\n\nIt saved 7.77 GiB.", 1))
            tmp.close()
            problems = forge.problems_for(artifact(), phases(), tmp.name)
        finally:
            os.unlink(tmp.name)
        self.assertTrue(any("7.77" in p for p in problems), problems)


class Wrapper(unittest.TestCase):
    """The arm is one flag different, and that is a property of the script."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="forge-wrapper-")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_wrapper_adds_exactly_one_flag_and_bootstraps(self):
        standin = os.path.join(self.tmp, "rustc")
        with open(standin, "w") as f:
            f.write('#!/bin/sh\nfor a in "$@"; do echo "$a"; done\n'
                    'echo "bootstrap=$RUSTC_BOOTSTRAP" >&2\n')
        os.chmod(standin, 0o755)
        plugin = os.path.join(self.tmp, "backend.so")
        open(plugin, "w").close()
        env = {**os.environ, "FORGE_REAL_RUSTC": standin, "FORGE_PLUGIN": plugin}
        out = subprocess.run([WRAPPER, "--crate-type", "lib", "x.rs"],
                             capture_output=True, text=True, env=env)
        self.assertEqual(out.returncode, 0, out.stderr)
        lines = out.stdout.split()
        self.assertEqual(lines[0], f"-Zcodegen-backend={plugin}")
        self.assertEqual(lines[1:], ["--crate-type", "lib", "x.rs"],
                         "the wrapper must add one flag and change nothing else")
        self.assertIn("bootstrap=1", out.stderr)

    def test_wrapper_refuses_without_a_backend(self):
        env = {**os.environ, "FORGE_PLUGIN": os.path.join(self.tmp, "missing.so")}
        out = subprocess.run([WRAPPER, "-V"], capture_output=True, text=True, env=env)
        self.assertEqual(out.returncode, 2)
        self.assertIn("no backend at", out.stderr)

    def test_pin_names_a_verifiable_install(self):
        pin = forge.read_json(PIN)
        for key in ("release", "release_commit", "archive", "archive_sha256",
                    "plugin", "plugin_sha256", "rustc", "method"):
            self.assertTrue(pin.get(key), f"pin.json has no {key}")
        self.assertEqual(len(pin["archive_sha256"]), 64)
        self.assertEqual(len(pin["plugin_sha256"]), 64)
        self.assertTrue(pin["plugin"].endswith(".so"))
        self.assertIn(pin["rustc"], pin["plugin"], "the plugin path must name its toolchain")


class Plan(unittest.TestCase):
    def test_every_fixture_rung_resolves_to_a_crate_that_can_be_generated(self):
        """A rung that names a tier `fixtures/tiers.json` does not have cannot run.

        The committed 50k and 250k rungs carry `lines` and no `tier`, and that is
        the only shape that works: `fixture.generate` raises on a tier name the
        file does not list, so a rung that named one would resolve to nothing at
        run time while still looking like a plan. This test keeps it that way.
        """
        from harness.core import fixture
        for path in (os.path.join(HERE, "plan.json"),
                     os.path.join(ROOT, "experiments", "denominator", "plan.json")):
            plan = forge.read_json(path)
            tiers = {t["name"] for t in fixture.definitions(ROOT)["tiers"]}
            for rung in plan["rungs"]:
                if rung.get("kind") != "fixture":
                    continue
                self.assertTrue(rung.get("tier") in tiers or rung.get("lines"),
                                f"{os.path.basename(path)}: {rung['id']} names tier "
                                f"{rung.get('tier')!r} and no line count")


if __name__ == "__main__":
    unittest.main()
