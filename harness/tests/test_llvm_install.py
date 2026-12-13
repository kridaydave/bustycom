"""The `in-process` lane's LLVM 23 install does not depend on a third-party repo.

`llvm-sys 231` builds only against LLVM 23, the hosted image ships 18, so this lane
installs the headers from LLVM's own apt repository on every run — and `apt-get
update` with no scope reads every source the image carries. That is how `#473` died:
`packages.microsoft.com/ubuntu/24.04/prod` answered 403 "repository is no longer
signed", the update failed, and `in-process (helper)` went red before a line of this
repository was read.

What is asserted here is the shape of the fix, read out of the workflow the way the
lane runs it: the update reads only the LLVM list and the distribution's own, it is
retried, the failure message says the mirror is at fault rather than the change, and
a runner that already carries LLVM 23 installs nothing. What is *not* asserted here
is the arm's own verdict — `scripts/llvm_arm_verdicts.py --mutate` runs in the lane
for that, and it still fails a record where a `pass` case comes back `refused`.

Run with the other self-checks: ./busty selftest
"""

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")


def install_step():
    with open(WORKFLOW, encoding="utf-8") as f:
        text = f.read()
    start = text.index("- name: Install LLVM 23 development headers")
    end = text.index("- name: Require LLVM 23 development headers")
    return text[start:end]


class LlvmInstallTest(unittest.TestCase):
    def test_the_install_is_skipped_when_the_runner_already_has_llvm_23(self):
        with open(WORKFLOW, encoding="utf-8") as f:
            text = f.read()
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


if __name__ == "__main__":
    unittest.main()
