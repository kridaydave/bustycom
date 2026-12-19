"""The manifest one build publishes, and the check every lane reads it with.

One job compiles the compiler and every other lane takes that job's artifact, so
the trust a lane used to get from building the binary itself has to come from the
manifest: the commit, a digest over the source bytes the build read, and each
binary's own digest. These tests hold both halves — `write` refusing a binary older
than a source it read, and `verify` refusing a manifest whose HEAD, sources or
binary is not this tree's.

Nothing here builds the compiler: the artifact is a file with a known mtime and
content, and the questions are the ones a lane asks about it.

Run with the other self-checks: ./busty selftest
"""

import contextlib
import io
import json
import os
import shutil
import subprocess
import tempfile
import time
import unittest

import harness.tests  # noqa: F401  (the package import keeps unittest discovery symmetric)
from scripts import build_manifest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


class ManifestTest(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.mkdtemp(prefix="manifest-")
        self.addCleanup(shutil.rmtree, self.work, ignore_errors=True)
        self.target = os.path.join(self.work, "target")
        os.makedirs(os.path.join(self.target, "debug"))
        self.binary = os.path.join(self.target, "debug", "bustc")
        with open(self.binary, "wb") as f:
            f.write(b"\x7fELF this is a compiler, standing in for one\n")
        # Newer than every source the build read, which is what a compile that ran
        # leaves behind. A checkout writes its sources now, so the stand-in binary
        # has to be written ahead of them rather than beside them.
        stamp = time.time() + 60
        os.utime(self.binary, (stamp, stamp))
        self.manifest = os.path.join(self.target, "build-manifest.json")

    def write(self):
        return build_manifest.write(self.target, self.manifest, ["debug/bustc"])

    def rewrite(self):
        with open(self.manifest) as f:
            return json.load(f)

    def verify(self):
        return build_manifest.verify(self.manifest, self.target, ["debug/bustc"])

    def test_a_written_manifest_verifies_in_the_tree_it_describes(self):
        written = self.write()
        self.assertEqual(written["head_sha"], build_manifest.head())
        self.assertEqual(len(written["binaries"]), 1)
        self.assertEqual(written["binaries"][0]["path"], "debug/bustc")
        with open(self.binary, "rb") as f:
            body = f.read()
        self.assertEqual(written["binaries"][0]["sha256"], build_manifest.hashlib.sha256(body).hexdigest())
        self.verify()

    def test_the_sources_digest_is_over_the_build_inputs_and_not_the_tree(self):
        written = self.write()
        names = [name for name, _ in build_manifest.sources()]
        self.assertTrue(names, "the compiler workspace contributes no build input, so the digest is over nothing")
        self.assertFalse([name for name in names if "/target/" in name],
                         "a digest that moves with build output fails a lane for a file the build wrote")
        self.assertFalse([name for name in names if not name.endswith(build_manifest.SUFFIXES)],
                         "a corpus case or a page edit is not a build input")

    def test_a_binary_older_than_a_source_is_refused_at_write(self):
        # Older than the *newest source*, not older than the clock. The fixture has no
        # sources of its own: `build_manifest.sources()` walks this checkout, and a tree
        # longer-lived than an hour -- a self-hosted worker's, exactly -- has no source
        # newer than `time.time() - 3600`, so the write legitimately refused nothing and
        # this test read that as a missing refusal.
        newest = max(os.stat(path).st_mtime for _, path in build_manifest.sources())
        old = newest - 3600
        os.utime(self.binary, (old, old))
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.write()
        self.assertIn("restore and not this checkout", str(refused.exception))
        self.assertFalse(os.path.exists(self.manifest), "a refused build wrote a manifest anyway")

    def test_a_tampered_binary_is_refused(self):
        self.write()
        with open(self.binary, "ab") as f:
            f.write(b"trailing bytes from a partial download\n")
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("not the file that was built", str(refused.exception))

    def test_a_manifest_from_another_commit_is_refused(self):
        written = self.write()
        written["head_sha"] = "0" * 40
        with open(self.manifest, "w") as f:
            json.dump(written, f)
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("another tree's", str(refused.exception))

    def test_a_manifest_over_other_source_bytes_is_refused(self):
        written = self.write()
        written["sources"]["sha256"] = "0" * 64
        with open(self.manifest, "w") as f:
            json.dump(written, f)
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("other source bytes", str(refused.exception))

    def test_a_binary_older_than_the_newest_source_it_claims_is_refused(self):
        written = self.write()
        written["sources"]["newest"]["mtime"] = written["binaries"][0]["mtime"] + 60
        with open(self.manifest, "w") as f:
            json.dump(written, f)
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("newest source the build read", str(refused.exception))

    def test_a_binary_the_manifest_does_not_name_is_refused(self):
        self.write()
        with self.assertRaises(build_manifest.ManifestError) as refused:
            build_manifest.verify(self.manifest, self.target, ["release/bustc"])
        self.assertIn("the build did not publish", str(refused.exception))

    def test_a_missing_binary_is_refused(self):
        self.write()
        os.unlink(self.binary)
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("the artifact is incomplete", str(refused.exception))

    def test_a_file_that_is_not_a_manifest_is_exit_4(self):
        with open(self.manifest, "w") as f:
            f.write("[]\n")
        with self.assertRaises(build_manifest.ManifestError) as refused:
            self.verify()
        self.assertIn("no `binaries` list", str(refused.exception))

    def test_the_wall_a_build_measured_is_recorded_and_named_by_the_lane(self):
        """A lane prints the head, the source digest, the wall and when — in one line.

        The wall is what a reader compares between two runs: a compile that took 40 s where
        its sibling took 5m39s did not compile the same tree, and before this the only way to
        see it was to time two jobs by hand against each other. So the number travels with
        the artifact rather than living in a job's duration.
        """
        written = build_manifest.write(self.target, self.manifest, ["debug/bustc"], wall=16.1)
        self.assertEqual(written["wall_s"], 16.1, "the wall the build measured is not in the manifest")
        self.assertEqual(self.rewrite()["wall_s"], 16.1)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            build_manifest.describe(self.manifest, ["debug/bustc"])
        line = out.getvalue()
        self.assertIn(written["head_sha"][:12], line, "the lane's line does not name the head it runs")
        self.assertIn(written["sources"]["sha256"][:16], line,
                      "the lane's line does not name the source bytes the build read")
        self.assertIn("compiled in 16.1 s", line, "the lane's line does not carry the build's wall")
        self.assertIn(written["binaries"][0]["sha256"][:16], line,
                      "the lane's line does not name the binary it is about to run")

    def test_a_manifest_that_recorded_no_wall_says_nothing_about_one(self):
        # A build that did not measure its compile must not print a wall it invented: the
        # absence is the honest reading, and `verify` must still pass.
        written = self.write()
        self.assertIsNone(written["wall_s"],
                          "a build that measured no wall recorded one anyway: the manifest would "
                          "be claiming a number nobody took")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            build_manifest.describe(self.manifest, ["debug/bustc"])
        self.assertNotIn("compiled in", out.getvalue())
        self.verify()

    def test_a_lane_that_names_no_binary_is_refused(self):
        # Its `::error::` line is the refusal under test; keep it out of the lane log,
        # where the gate's failure grep reads every one of those as a problem.
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = build_manifest.main(["write", "--target", self.target, "--out", self.manifest])
        self.assertEqual(code, 2, "a manifest that records no binary proves nothing about the one a lane runs")
        self.assertIn("no `--binary` was named", out.getvalue())
        self.assertFalse(os.path.exists(self.manifest), "a refused write left a manifest behind")


class HandoffUnpackTest(unittest.TestCase):
    """The unpack step puts the archive where the lane's next step looks for it.

    The archive holds one root named after the *producer's* target directory, and the
    consumer's target is not always that name: on `poopmachine-3` the producer's is
    `busty-target-<run>` in the worker's scratch and `memory` takes the default
    `$GITHUB_WORKSPACE/compiler/target`, so the tree landed one directory away from the
    manifest the next step wanted — a 100 MB download followed by "no such file". This
    runs the step's own shell against an archive rooted the way the worker's is.
    """

    WORKFLOW = os.path.join(ROOT, ".github", "actions", "take-build", "action.yml")

    def unpack_step(self):
        with open(self.WORKFLOW, encoding="utf-8") as f:
            text = f.read()
        start = text.index("- name: Unpack this run's build")
        end = text.index("- name: Hold the unpacked tree to the manifest")
        block = text[start:end]
        run = block[block.index("      run: |") + len("      run: |"):]
        return "\n".join(line[8:] if line.startswith(" " * 8) else line
                         for line in run.splitlines() if line.strip())

    def unpack(self, root_name, target_name):
        area = tempfile.mkdtemp(prefix="handoff-")
        self.addCleanup(shutil.rmtree, area, ignore_errors=True)
        produced = os.path.join(area, "produced", root_name)
        os.makedirs(os.path.join(produced, "release"))
        with open(os.path.join(produced, "build-manifest.json"), "w") as f:
            f.write("{}\n")
        with open(os.path.join(produced, "release", "bustc"), "w") as f:
            f.write("#!/bin/sh\n")
        handoff = os.path.join(area, "busty-build-1.tar")
        subprocess.run(["tar", "-cf", handoff, "-C", os.path.dirname(produced), root_name], check=True)
        runner_temp = os.path.join(area, "temp")
        os.makedirs(os.path.join(runner_temp, "busty-build"))
        shutil.copy(handoff, os.path.join(runner_temp, "busty-build", os.path.basename(handoff)))
        workspace = os.path.join(area, "ws")
        target = os.path.join(workspace, "compiler", target_name)
        github_env = os.path.join(area, "github_env")
        open(github_env, "w").close()
        script = os.path.join(area, "unpack.sh")
        with open(script, "w") as f:
            f.write(self.unpack_step())
        done = subprocess.run(["bash", script], capture_output=True, text=True, cwd=area,
                              env=dict(os.environ, RUNNER_TEMP=runner_temp, GITHUB_WORKSPACE=workspace,
                                       GITHUB_ENV=github_env, TARGET=""))
        return done, target, area

    def test_an_archive_rooted_elsewhere_lands_on_the_target(self):
        done, target, _ = self.unpack("busty-target-99", "target")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue(os.path.isfile(os.path.join(target, "build-manifest.json")),
                        "the unpacked tree is not at %s, so the manifest check has nothing to read: %s"
                        % (target, done.stdout))
        self.assertTrue(os.path.isfile(os.path.join(target, "release", "bustc")))
        self.assertFalse(os.path.exists(os.path.join(os.path.dirname(target), "busty-target-99")),
                         "the archive's own root was left beside the target")

    def test_a_matching_root_is_unpacked_where_it_already_was(self):
        done, target, _ = self.unpack("target", "target")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue(os.path.isfile(os.path.join(target, "build-manifest.json")))
        self.assertIn("unpacked", done.stdout)


if __name__ == "__main__":
    unittest.main()
