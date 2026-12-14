"""The `in-process` lane's LLVM 23 install does not depend on a third-party repo.

`llvm-sys 231` builds only against LLVM 23, the hosted image ships 18, so this lane
installs the headers from LLVM's own apt repository on every run — and `apt-get
update` with no scope reads every source the image carries. That is how `#473` died:
`packages.microsoft.com/ubuntu/24.04/prod` answered 403 "repository is no longer
signed", the update failed, and `in-process (helper)` went red before a line of this
repository was read.

What is asserted here is the shape of the fix, read out of the workflow the way the
lane runs it: the update reads only the LLVM list and the distribution's own, it is
retried, the failure message says the mirror is at fault rather than the change, a
runner that already carries LLVM 23 installs nothing, and a run that restored the
lists and the `.debs` from the cache does not ask the mirror at all. What is *not* asserted here
is the arm's own verdict — `scripts/llvm_arm_verdicts.py --mutate` runs in the lane
for that, and it still fails a record where a `pass` case comes back `refused`.

Run with the other self-checks: ./busty selftest
"""

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# The install lives in one place with two callers: `in-process` calls the composite
# action and `llvm-cache` calls it on master so the package cache a pull request reads
# was saved by the default branch. A workflow that still carries the steps inline is
# the shape before that extraction, and the assertions read whichever holds them.
ACTION = os.path.join(ROOT, ".github", "actions", "llvm-23", "action.yml")
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")


def source():
    return ACTION if os.path.exists(ACTION) else WORKFLOW


def workflow():
    with open(source(), encoding="utf-8") as f:
        return f.read()


def install_step():
    text = workflow()
    start = text.index("- name: Install LLVM 23 development headers")
    end = text.index("- name: Require LLVM 23 development headers")
    return text[start:end]


def cache_steps():
    """The pin and the cache restore, which sit between the probe and the install."""
    text = workflow()
    start = text.index("- name: Key the LLVM 23 package cache to the pin")
    end = text.index("- name: Install LLVM 23 development headers")
    return text[start:end]


class LlvmInstallTest(unittest.TestCase):
    def test_the_install_is_skipped_when_the_runner_already_has_llvm_23(self):
        text = workflow()
        self.assertIn("id: llvm", text)
        self.assertIn('23.*) echo "present=yes"', text)
        self.assertIn("if: steps.llvm.outputs.present != 'yes'", text,
                      "the lane installs LLVM 23 unconditionally, so an image that ships it still pays a "
                      "third-party fetch on every run")

    def test_the_update_reads_only_the_lists_this_step_needs(self):
        step = install_step()
        self.assertIn('scope="$RUNNER_TEMP/apt-scope"', step)
        self.assertIn('-o Dir::Etc::sourceparts="$scope"', step,
                      "`apt-get update` reads every source the image carries, and one unrelated third-party "
                      "repository answering 403 is enough to fail this lane (#473)")
        self.assertIn('-o Dir::Etc::sourcelist="$empty"', step,
                      "the scoped update still reads its own `sources.list`, so it is pointed at an empty one")
        self.assertIn('cp "$f" "$scope/$(basename "$f")"', step,
                      "each list is copied under its own name, because apt reads the format off the extension: "
                      "a `.sources` file appended to a `.list` is a source list apt refuses to parse")
        self.assertIn("llvm-23.list", step)
        self.assertIn("/etc/apt/sources.list.d/*ubuntu*", step,
                      "scoping to LLVM alone drops the distribution lists `llvm-23-dev` depends on")
        self.assertNotIn('>> "$scope"', step,
                         "the scope concatenates the lists into one file, and apt reads the format off the file "
                         "it parses: a deb822 `ubuntu.sources` appended to a one-line `.list` is a list apt "
                         "refuses outright — `E: Type 'Types:' is not known on line 1` — which is what this "
                         "step's first head hit, and what its retry loop then reported as the mirror not "
                         "answering")

    def test_a_mirror_failure_is_retried_and_named_as_the_mirror(self):
        step = install_step()
        self.assertIn("attempts=3", step)
        self.assertRegex(step, r"while \[ \"\$attempt\" -le \"\$attempts\" \]",
                         "neither the update nor the install is retried")
        self.assertEqual(len(re.findall(r"MIRROR, not your change", step)), 2,
                         "both failure paths must say the mirror is what failed, or a mirror outage reads as a "
                         "defect in the change being gated")
        self.assertEqual(len(re.findall(r"MIRROR, not your change[^\n]*\n\s*exit 1", step)), 2,
                         "a failed install must still fail the lane: this is the check that keeps a broken LLVM "
                         "arm from being read as a green one")

    def test_the_cache_is_keyed_to_the_pin_and_holds_lists_and_debs(self):
        steps = cache_steps()
        self.assertIn("suite=llvm-toolchain-noble-23", steps,
                      "the cache is not keyed to the suite it holds")
        self.assertIn("llvm-23-dev,libpolly-23-dev,libzstd-dev,zlib1g-dev,valgrind", steps,
                      "the cache is not keyed to the package list this lane installs")
        self.assertIn("${{ runner.temp }}/apt-lists", steps)
        self.assertIn("${{ runner.temp }}/apt-archives", steps,
                      "the `.debs` are not cached, so a hit still downloads them from the mirror")
        self.assertIn("key: ${{ steps.apt-key.outputs.key }}", steps,
                      "the cache key is not the pin, so a change to an unrelated step or to the pin itself "
                      "reads the same either way")
        self.assertRegex(steps, r"if: steps\.llvm\.outputs\.present != 'yes'",
                         "the cache is restored even on a runner that already carries LLVM 23")

    def test_what_the_install_leaves_root_owned_is_readable_by_the_save(self):
        step = install_step()
        # `apt-get` runs under `sudo` and leaves `lock` and `partial` owned by root in
        # both cached directories. `actions/cache` saves them from a post step running
        # as the runner user, where `tar` answers `Cannot open: Permission denied` for
        # each and exits 2 — the save is a warning nobody reads, the entry does not
        # exist, and every lane after it misses. Measured on the warmer's first run.
        self.assertIn('sudo chown -R "$(id -u):$(id -g)" "$lists" "$archives"', step,
                      "the install leaves `lock` and `partial` owned by root, and the cache save runs as the "
                      "runner: it fails on both with `Cannot open: Permission denied` and stores nothing")
        self.assertIn('sudo rm -f "$lists/lock" "$archives/lock"', step,
                      "a lock file that apt wrote is not part of the cache, and a stale one outlives the run "
                      "that made it")
        self.assertGreater(step.index("sudo chown -R"), step.index("scoped install -y"),
                           "the directories are handed back before the install has written into them, so the "
                           "files apt writes after it are root's again")

    def test_a_cache_hit_does_not_ask_the_mirror(self):
        step = install_step()
        self.assertIn('lists="$RUNNER_TEMP/apt-lists"', step)
        self.assertIn('archives="$RUNNER_TEMP/apt-archives"', step)
        self.assertIn('-o Dir::State::lists="$lists"', step,
                      "apt reads its lists from /var/lib/apt, which no cache can restore into")
        self.assertIn('-o Dir::Cache::archives="$archives"', step)
        self.assertIn('-o APT::Keep-Downloaded-Packages=true', step,
                      "apt would delete the `.debs` it just downloaded, and the cache would save nothing")
        self.assertIn('steps.apt-cache.outputs.cache-hit', step,
                      "the step never looks at whether the restore hit, so it always runs the update")
        self.assertIn("the lists and this suite's .debs came from the cache", step)

    def test_a_stale_cached_list_asks_the_mirror_before_the_retries_read_as_outages(self):
        step = install_step()
        self.assertIn("update_once", step,
                      "a failed install on cached lists goes straight to counting attempts, so a package that "
                      "moved reads as a mirror outage")
        install_at = step.index("if scoped install")
        refresh_at = step.index("update_once || true")
        self.assertLess(install_at, refresh_at,
                        "the install's first failure does not refresh the lists before the retries read a "
                        "moved package as an outage")
        between = step[install_at:refresh_at]
        self.assertLess(between.index("break"), between.index("fi"),
                        "the refresh is inside the success branch, so a run that installed would still update")


if __name__ == "__main__":
    unittest.main()
