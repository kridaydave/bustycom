"""Bad input on the command line is one JSON object and exit 2, never a traceback.

`--env` was read as `dict(e.split("=", 1) for e in args.env)`, so a value with no
`=` raised `ValueError: dictionary update sequence element #0 has length 1; 2 is
required` out of `cmd_run` — a traceback on stderr, exit 1, and no `{"error": ...}`
object for the caller that reads it. `busty run --plan quick --env noequals`
printed nothing a script could parse.
"""

import contextlib
import io
import json
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness import cli  # noqa: E402


def run_cli(argv):
    """stdout and exit status of one `busty` command line."""
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        with contextlib.redirect_stderr(io.StringIO()):
            try:
                cli.main(argv)
            except SystemExit as exc:
                return out.getvalue(), exc.code
    return out.getvalue(), 0


class EnvFlagTest(unittest.TestCase):
    def test_a_pair_is_the_variable_and_its_value(self):
        self.assertEqual(cli.env_pairs(["A=B"]), {"A": "B"})

    def test_the_first_equals_splits_so_a_value_may_hold_one(self):
        self.assertEqual(cli.env_pairs(["A=b=c"]), {"A": "b=c"})

    def test_an_empty_value_is_still_the_variable_set_to_nothing(self):
        self.assertEqual(cli.env_pairs(["A="]), {"A": ""})

    def test_no_flag_is_no_extra_environment(self):
        self.assertEqual(cli.env_pairs([]), {})

    def test_a_value_with_no_equals_is_bad_input(self):
        stdout, code = run_cli(["run", "--plan", "quick", "--env", "noequals"])
        self.assertEqual(code, 2, f"bad input exits 2: {stdout!r}")
        self.assertEqual(json.loads(stdout)["error"], "--env wants K=V, got 'noequals'")

    def test_a_pair_with_no_name_is_bad_input(self):
        stdout, code = run_cli(["run", "--plan", "quick", "--env", "=B"])
        self.assertEqual(code, 2, f"bad input exits 2: {stdout!r}")
        self.assertIn("--env wants K=V", json.loads(stdout)["error"])


if __name__ == "__main__":
    unittest.main()
