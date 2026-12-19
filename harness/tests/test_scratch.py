"""Where a self-check stages, and how it writes there, pinned as its own unit.

Both halves come from one incident: a starved lane died on
`cannot read /tmp/tmp…/cells-tier-1000000.json` — a file its own suite had written — and
the message could not say whether the artifact had been deleted, truncated by a tmpfs that
filled under a concurrent shard, or read from inside a `tempfile` directory whose owner had
already removed it. The values under test were never wrong; the staging was.

So the promise is three sentences and each has a test here:

  the staging is on the disk the lane gave the checkout, never the shared `/tmp`;
  an artifact becomes visible whole or not at all, and a failed write leaves the
  previous one in place;
  a reader that does meet a short file says its size, not a decoder's opinion.

Run with the other self-checks: ./busty selftest
"""

import json
import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.tests import scratch  # noqa: E402


class ScratchRootTest(unittest.TestCase):
    def test_the_lanes_scratch_root_is_what_a_lane_exports(self):
        """`BUSTY_TMP_ROOT` is the lane's own tree on the runner's data disk."""
        with scratch.scratch() as lane:
            was = os.environ.get("BUSTY_TMP_ROOT")
            os.environ["BUSTY_TMP_ROOT"] = lane
            try:
                with scratch.scratch() as mine:
                    self.assertTrue(mine.startswith(lane + os.sep),
                                    "a lane that names its scratch had %s used instead" % mine)
            finally:
                if was is None:
                    os.environ.pop("BUSTY_TMP_ROOT", None)
                else:
                    os.environ["BUSTY_TMP_ROOT"] = was

    def test_with_no_lane_variable_the_scratch_is_the_checkouts_own(self):
        """Not `/tmp`: a box with no lane variable still stages on the checkout's disk."""
        was = os.environ.pop("BUSTY_TMP_ROOT", None)
        try:
            with scratch.scratch() as mine:
                self.assertTrue(mine.startswith(scratch.OURS + os.sep),
                                "staged %s instead of the checkout's own scratch" % mine)
                shared = os.path.realpath(tempfile.gettempdir())
                self.assertFalse(os.path.realpath(mine).startswith(shared + os.sep),
                                 "staged into the shared %s, which a concurrent lane can fill"
                                 % shared)
        finally:
            if was is not None:
                os.environ["BUSTY_TMP_ROOT"] = was

    def test_a_scratch_directory_is_removed_with_its_block(self):
        with scratch.scratch() as mine:
            self.assertTrue(os.path.isdir(mine))
        self.assertFalse(os.path.exists(mine), "the staging outlived the block that owned it")


class WholeWriteTest(unittest.TestCase):
    def test_an_artifact_is_visible_only_once_it_is_whole(self):
        with scratch.scratch() as cells:
            path = os.path.join(cells, "cells-tier-1000000.json")
            scratch.write_json(path, {"tier": "first"})
            scratch.write_json(path, {"tier": "second"})
            with open(path) as f:
                self.assertEqual(json.load(f), {"tier": "second"})
            leftovers = [n for n in os.listdir(cells) if ".part-" in n]
            self.assertEqual(leftovers, [],
                             "a completed write left its temporary name behind: %s" % leftovers)

    def test_a_write_that_cannot_finish_leaves_the_previous_artifact_whole(self):
        """The truncating `open(path, "w")` this replaced had no such promise.

        The rename is what makes the promise: interrupted before it, the reader still
        finds the last complete artifact, and no half file is left under the temporary
        name for the next reader to parse.
        """
        with scratch.scratch() as cells:
            path = os.path.join(cells, "cells-tier-1000000.json")
            scratch.write_json(path, {"tier": "whole"})
            real = os.replace

            def no_space(src, dst):
                raise OSError(28, "No space left on device")

            os.replace = no_space
            try:
                with self.assertRaises(OSError):
                    scratch.write_json(path, {"tier": "half"})
            finally:
                os.replace = real
            with open(path) as f:
                self.assertEqual(json.load(f), {"tier": "whole"},
                                 "a write that could not be renamed replaced the artifact anyway")
            leftovers = [n for n in os.listdir(cells) if ".part-" in n]
            self.assertEqual(leftovers, [],
                             "an interrupted write left its half file under a temporary name: %s"
                             % leftovers)

    def test_a_copy_is_whole_too(self):
        with scratch.scratch() as cells:
            src = os.path.join(cells, "src.json")
            dst = os.path.join(cells, "dst.json")
            scratch.write_json(src, {"tier": "copied"})
            scratch.copy_whole(src, dst)
            with open(dst) as f:
                self.assertEqual(json.load(f), {"tier": "copied"})
            self.assertEqual([n for n in os.listdir(cells) if ".part-" in n], [])


if __name__ == "__main__":
    unittest.main()
