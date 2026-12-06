"""The claims check must fail when any published row moves, tier rows included.

`:memory:` publishes one rendered block from two artifacts — the real-crate
ingest and the tier regrade the tier gate reads — so a check that reads only the
first leaves half the block unverified. These tests pin that: a moved tier row
fails and the failure names the tier artifact, a moved block fails, and a job
with no tier artifact fails rather than passing on half a check.

Run with the other self-checks: python3 -m unittest discover -s harness/tests
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

import check_claims                        # noqa: E402
import real_source                         # noqa: E402

FIXTURE = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")


def derived(artifact):
    ceiling = artifact.get("ceiling_mb") or real_source.BUDGET_MB
    return real_source.decide(artifact["points"], artifact["metadata"], ceiling)["verdict"]


def readme_for(artifact):
    """A minimal README carrying the block this artifact renders."""
    block = real_source.claims_markdown({"verdict": derived(artifact),
                                         "metadata": artifact["metadata"]})
    return f"# flat-store\n\n{check_claims.BEGIN}\n{block}\n{check_claims.END}\n"


class ClaimsCheckTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        with open(FIXTURE) as f:
            self.artifact = json.load(f)
        self.readme = os.path.join(self.tmp, "README.md")
        with open(self.readme, "w") as f:
            f.write(readme_for(self.artifact))

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def run_check(self, *extra, readme=None):
        cmd = [sys.executable, os.path.join(ROOT, "scripts", "check_claims.py"),
               "--artifact", FIXTURE, "--readme", readme or self.readme, "--text", *extra]
        return subprocess.run(cmd, capture_output=True, text=True)

    def tier_copy(self, bump_bytes_per_body):
        """The same artifact with the measured 1m rung's body row moved, as #18 moved it."""
        tier = json.loads(json.dumps(self.artifact))
        for point in tier["points"]:
            if point.get("lines") == 1000000:
                bump = bump_bytes_per_body * point["bodies"]
                point["body_arena_bytes"] += bump
                point["reserved_bytes"] += bump
                rows = point.get("reserved_by_row") or {}
                if rows.get("body"):
                    rows["body"]["len_bytes"] += bump
                    rows["body"]["reserved_bytes"] += bump
        path = os.path.join(self.tmp, "tier-real-source.json")
        with open(path, "w") as f:
            json.dump(tier, f)
        return path

    def test_block_matches_both_artifacts(self):
        proc = self.run_check("--tier-artifact", FIXTURE)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_a_moved_tier_row_fails_and_names_the_tier_artifact(self):
        tier = self.tier_copy(8)
        proc = self.run_check("--tier-artifact", tier)
        self.assertEqual(proc.returncode, 2, proc.stdout)
        self.assertIn("tier artifact", proc.stdout)
        self.assertIn("tier-real-source.json", proc.stdout)

    def test_a_moved_published_number_fails(self):
        with open(self.readme) as f:
            text = f.read()
        moved = text.replace("| 74.01 |", "| 74.11 |", 1)
        self.assertNotEqual(moved, text, "the fixture no longer prints the tier total this "
                                         "test moves")
        with open(self.readme, "w") as f:
            f.write(moved)
        proc = self.run_check("--tier-artifact", FIXTURE)
        self.assertEqual(proc.returncode, 2, proc.stdout)

    def test_a_missing_tier_artifact_fails_instead_of_passing_half_a_check(self):
        proc = self.run_check("--tier-artifact", os.path.join(self.tmp, "absent.json"))
        self.assertEqual(proc.returncode, 2, proc.stdout)
        self.assertIn("unchecked", proc.stdout)

    def test_one_artifact_is_an_explicit_choice(self):
        proc = self.run_check("--no-tier-artifact")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)


if __name__ == "__main__":
    unittest.main()
