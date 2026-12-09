"""The census script's two failure paths, which cost a red CI step each.

Both were invisible locally because the caller used an absolute path: the CI step
passes `compiler/target/debug/bustc`, and `census_of` runs bustc with
`cwd=compiler`, so the `isfile` check found the file and the compile did not —
`FileNotFoundError`, one directory too deep, instead of the exit 4 that names the
binary it wanted. The error payload then had no `profiles` key, so `render()`
raised `KeyError` before the exit code could be used: a missing binary read as a
crash.

Neither reproduces with a stub compiler that is only reached by the pipe, so the
test drives `main()` in-process with a path that is relative to the repository
root and does not exist. That reaches the resolution and the early exit without
compiling anything.
"""

import contextlib
import io
import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

import ast_census  # noqa: E402


class MissingBinary(unittest.TestCase):
    def run_main(self, argv):
        out = tempfile.mkdtemp()
        argv = argv + ["--out", out]
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            with self.assertRaises(SystemExit) as exit_:
                ast_census.main(argv)
        return exit_.exception.code, stdout.getvalue(), stderr.getvalue(), out

    def test_a_relative_binary_path_is_named_absolutely(self):
        code, stdout, stderr, out = self.run_main(
            ["--shapes", "statements", "--size", "1k", "--bustc", "no/such/bustc"])
        self.assertEqual(code, 4, "a missing binary must exit 4, not traceback")
        self.assertNotIn("Traceback", stderr)
        self.assertIn(os.path.join(ROOT, "no/such/bustc"), stdout,
                      "the message must name the file the process actually looked for")
        with open(os.path.join(out, "summary.md")) as f:
            self.assertIn("census did not run", f.read(),
                          "the early-exit payload must render, not raise KeyError")

    def test_the_release_arm_resolves_every_way_the_debug_arm_does(self):
        code, stdout, _, _ = self.run_main(
            ["--shapes", "statements", "--size", "1k",
             "--bustc", "no/such/bustc", "--release", "also/missing/bustc"])
        self.assertEqual(code, 4)
        self.assertIn(os.path.join(ROOT, "no/such/bustc"), stdout)


if __name__ == "__main__":
    unittest.main()
