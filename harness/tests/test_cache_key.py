"""The build cache's key names the tree the build reads, and this runs the step that does it.

The defect this holds: `Swatinem/rust-cache` keys on the rustc pins and a hash of the
lockfiles, and neither moves when master lands a compiler change that a branch has not merged
yet. A branch whose own files have stopped changing therefore keeps one key for its whole
life, `actions/cache` never overwrites a key it already holds, and the entry saved when the
merge base was older is the entry a later job at a newer base restores as a full hit.

The step `Name the source tree in the cache key` in `.github/actions/rust-env` puts a digest
of the *base's* compiler tree into rust-cache's `prefix-key`. This test does not read that
step's text for the shape of it: it builds a repository, runs the step's own shell against
three bases, and reads the key out of `GITHUB_OUTPUT`. So it fails on the property that
matters — the key moves when the base's compiler sources move — rather than on a string that
someone can keep while the behaviour goes.

The control is the second assertion in every case: the material rust-cache uses today (a hash
of `compiler/Cargo.lock`) is identical across two of these bases. A key made of it is
constant while our key changes, which is what separates "the test would have caught this" from
"the test agrees with whatever the step does".
"""

import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ACTION = os.path.join(ROOT, ".github", "actions", "rust-env", "action.yml")
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def key_step():
    """The `run:` body of the step that names the tree, dedented, and nothing else.

    A reader can check this is the step the composite runs: the id it writes to is the id
    `prefix-key` reads.
    """
    text = read(ACTION)
    at = text.index("name: Name the source tree in the cache key")
    body = text[text.index("run: |", at) + len("run: |"):]
    lines = []
    for line in body.splitlines():
        if line.strip() and not line.startswith(" " * 8):
            break
        lines.append(line[8:] if line.strip() else "")
    # Trailing blank lines are the boundary of the block, not part of it.
    while lines and not lines[-1].strip():
        lines.pop()
    if not any("ls-tree" in line for line in lines):
        raise AssertionError("the cache-key step no longer digests a tree, so this test would "
                             "pass while the key stopped naming the base")
    return "\n".join(lines) + "\n"


def git(repo, *args):
    return subprocess.run(["git", *args], cwd=repo, capture_output=True, text=True, check=True).stdout.strip()


def commit(repo, path, body, message):
    full = os.path.join(repo, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8") as f:
        f.write(body)
    git(repo, "add", "--all")
    git(repo, "-c", "user.email=test@example.com", "-c", "user.name=test", "commit", "-q", "-m", message)
    return git(repo, "rev-parse", "HEAD")


class CacheKeyTest(unittest.TestCase):
    """The key an entry is saved under follows the base, and not the branch's own files."""

    def setUp(self):
        self.repo = tempfile.mkdtemp(prefix="cache-key-")
        self.addCleanup(shutil.rmtree, self.repo, True)
        git(self.repo, "init", "-q", "-b", "master")
        # Three bases, and the middle thing that matters: the second moves a compiler
        # source, the third moves a doc and nothing the build reads.
        self.one = commit(self.repo, "compiler/crates/a/src/lib.rs", "pub fn one() {}\n", "one")
        self.one = git(self.repo, "rev-parse", "HEAD")
        self.two = commit(self.repo, "compiler/crates/a/src/lib.rs", "pub fn one() {}\npub fn two() {}\n", "two")
        self.three = commit(self.repo, "docs/notes.md", "prose\n", "three")

    def key(self, event="push", base_ref=None, base=None):
        """Run the composite's step and read the prefix it wrote, as a job would."""
        out = os.path.join(self.repo, "github-output.txt")
        with open(out, "w", encoding="utf-8") as f:
            f.write("")
        env = dict(os.environ)
        env.update({"GITHUB_OUTPUT": out, "GITHUB_WORKSPACE": self.repo,
                    "GITHUB_EVENT_NAME": event})
        env.pop("GITHUB_BASE_REF", None)
        if base_ref:
            env["GITHUB_BASE_REF"] = base_ref
        if base:
            git(self.repo, "checkout", "-q", base)
        subprocess.run(["bash", "-e"], input=key_step(), text=True, cwd=self.repo,
                       env=env, capture_output=True, check=True)
        written = read(out)
        found = re.search(r"^prefix=(.+)$", written, re.M)
        self.assertIsNotNone(found, "the step wrote no key to GITHUB_OUTPUT, so rust-cache "
                                    "would fall back to its own key: %r" % written)
        return found.group(1)

    def lockfile_material(self, rev):
        """What rust-cache hashes today: the lockfile, and no source at all."""
        text = subprocess.run(["git", "show", "%s:compiler/Cargo.lock" % rev], cwd=self.repo,
                              capture_output=True, text=True)
        blob = text.stdout if text.returncode == 0 else ""
        return "rust-lockfile-" + hashlib.sha256(blob.encode("utf-8")).hexdigest()

    def test_a_landing_that_moves_no_compiler_source_keeps_the_key(self):
        """A doc landing is the same key: churn is what makes a saturated pool slower."""
        self.assertEqual(self.key(base=self.three), self.key(base=self.two),
                         "the key moved on a base whose compiler sources are unchanged, so "
                         "every landing that touched only prose would throw the cache away")
        git(self.repo, "checkout", "-q", self.two)
        self.assertNotEqual(self.key(base=self.two), self.key(base=self.one),
                            "the key did not move when the base's compiler source moved: an "
                            "entry saved at the older base would restore as a full hit")
        # The control: rust-cache's own material is identical for the two bases that
        # differ here, which is the defect stated as an assertion.
        self.assertEqual(self.lockfile_material(self.one), self.lockfile_material(self.two),
                         "the control is not a control: the lockfile moved between these two "
                         "bases, so this test cannot show the old key was blind to them")

    def test_a_pull_request_is_keyed_by_its_base_and_not_by_its_own_branch(self):
        """A merge ref's first parent is the base tip, and that is what the key names.

        The branch's own change is new compiler source — the case where keying on the branch
        would be keying on the wrong thing: what the entry holds was built from the base.
        """
        git(self.repo, "checkout", "-q", "-B", "branch", self.one)
        commit(self.repo, "compiler/crates/a/src/branch.rs", "pub fn only_here() {}\n", "branch work")
        git(self.repo, "checkout", "-q", "master")
        subprocess.run(["git", "-c", "user.email=t@e", "-c", "user.name=t",
                        "merge", "-q", "--no-ff", "-m", "merge", "branch"],
                       cwd=self.repo, capture_output=True, text=True, check=True)
        merged = self.key(event="pull_request")
        landing = self.key(event="push", base=self.three)
        self.assertEqual(merged, landing,
                         "a merge ref is keyed on its own branch instead of its base: the entry "
                         "the landing for that base saved is one this job can never restore")
        self.assertNotEqual(merged, self.key(event="push", base=self.one),
                            "the merge ref's key did not follow its base")

    def test_a_checkout_with_no_base_falls_back_to_this_head_and_says_so(self):
        """No merge base is named as such, and never shrinks to the empty cache it was.

        An empty or constant key would leave the defect in place while the log looked fine.
        """
        git(self.repo, "checkout", "-q", self.three)
        key = self.key(event="pull_request")
        self.assertEqual(key, self.key(event="schedule"),
                         "a head with no merge base did not fall back to its own tree")
        self.assertTrue(key.startswith("v0-rust-"),
                        "the key is not a rust-cache prefix at all: %r" % key)
        self.assertNotEqual(key, "v0-rust-",
                            "the step produced a prefix with no tree in it, which is the key "
                            "that never moves")


class CacheKeyWiringTest(unittest.TestCase):
    """The key the step computes is the key rust-cache restores by, and the lanes say it."""

    def test_the_tree_goes_in_prefix_key_and_not_in_key(self):
        """`key` is hashed into the exact key only; `restore-keys` stops at the rustc pins.

        So a miss on an exact `key` still restores the nearest older entry — the same stale
        tree under a longer name. The prefix is the component that can stop a restore.
        """
        text = read(ACTION)
        self.assertIn("prefix-key: ${{ steps.cache-tree.outputs.prefix }}", text,
                      "the composite no longer passes the tree to `prefix-key`, so a restored "
                      "entry can be another tree's")
        self.assertNotRegex(text, r"(?m)^\s+key: \$\{\{ steps\.cache-tree",
                            "the tree was moved to `key`, which successes the exact key and "
                            "leaves the restore prefix free to match an older tree")

    def test_the_instruction_says_which_tree_in_every_jobs_log(self):
        """The digest line is the licence for the key: a reader sees which tree it names."""
        text = read(ACTION)
        self.assertIn('echo "cache tree:', text,
                      "the step keys on a tree without printing which one, so a lane's log "
                      "cannot say which base its cache came from")

    def test_the_build_records_its_wall_and_the_lane_prints_it(self):
        """The instrument: a wall and a head beside every binary, not a person's timings."""
        workflow = read(WORKFLOW)
        self.assertIn("BUSTY_BUILD_WALL: ${{ steps.compile.outputs.wall_s }}", workflow,
                      "`build` does not hand its compile's wall to the manifest, so a lane "
                      "cannot print it")
        self.assertIn('wall=(--wall "$BUSTY_BUILD_WALL")', workflow,
                      "the wall is not passed on to `build_manifest.py write`")
        # Every step that writes a manifest in the same breath as it compiles a binary has
        # to record what that compile cost — `selftest`, `memory` and `distance` build their
        # own binaries now, and the required check is the lane whose red a warm tree used to
        # explain. A manifest written without a wall there is the instrument missing exactly
        # where it is needed.
        misses = []
        at = 0
        while True:
            at = workflow.find("build_manifest.py write", at + 1)
            if at < 0:
                break
            call = workflow[at:at + 400]
            line = workflow.rfind("\n", 0, at)
            step = workflow[max(0, line - 2000):at]
            if "cargo build" in step.split("- name:")[-1] and "wall" not in call:
                misses.append(step.split("- name:")[-1].splitlines()[0].strip())
        self.assertFalse(misses, "these steps compile a binary and write a manifest with no wall "
                                 "recorded: %s" % ", ".join(misses))
        self.assertIn('echo "wall_s=$wall" >> "$GITHUB_OUTPUT"', workflow,
                      "the compile step measures no wall for the manifest to carry")
        lanes = read(os.path.join(ROOT, "scripts", "gate_lanes.sh"))
        compiler = lanes[lanes.index("compiler() {"):]
        compiler = compiler[:compiler.index("\n}\n")]
        self.assertIn("build_manifest.py describe", compiler,
                      "the compiler lane runs a binary without naming the tree it is a build of")
        self.assertLess(compiler.index("build_manifest.py describe"), compiler.index("cargo test"),
                        "the lane names its binary after it has already judged with it")
        self.assertIn("took $(( $(date +%s) - started ))s", compiler,
                      "the lane does not print its own wall, so a 47-second warm tree reads as "
                      "an ordinary red")


if __name__ == "__main__":
    unittest.main()
