#!/usr/bin/env python3
"""Admit a tree whose `selftest` failed on the record this writer rewrites.

`derive.yml` will not measure a tree whose `selftest` concluded `failure`: nothing the
writer publishes may describe a tree known to be broken. Two of the rules that lane
applies are about the *record* rather than about the tree — a corpus that has outgrown
`conformance/scoreboard.json`, and a record written by a reference rustc other than the
one that ran — and the only actor that can clear either is the one being refused. While
one of them holds, every tree is red, so the writer never runs, so the drift that
reddens `selftest` is the drift nothing can now repair. `docs/derived-artifacts.md`
records the same loop twice: the floor, and the corpus page. `--writer-input` is how
the first was broken, and this is how the second is.

So the run's own conformance record decides it. That record is what the lane's union
gate wrote — `conformance-run-<sha>`, refused or not — and every problem in it must be
one `--write` clears. A failing case, a count that fell, a shard that disagrees with
its union, a record that names a case the corpus lost: refused, each one by name. A
lane that died before writing a record at all is refused too, because an absent record
cannot tell the drift apart from a tree that is red.

    ./scripts/derive_admit.py --record conformance-run.json
    {"admitted": true, "problems": [...]}

Exit 0 when the tree may be measured, 2 when it may not.
"""

import argparse
import json
import sys

# The prefixes of the two rules `--write` is the answer to: `record_covers_corpus` and
# `reference_problems`, both in scripts/conformance.py. `harness/tests/test_derive_admit.py`
# builds each message from that module and requires this file to admit it, so a rule
# reworded on the other side fails there instead of turning into a silent refusal here.
MINE = ("the corpus at ", "the reference compiler here is ")


def admit(document):
    """Whether every problem this run's conformance record holds is one `--write` clears."""
    if document.get("ok") is True:
        return False, ["that run's conformance lane passed, so its `selftest` failed somewhere this "
                       "record does not describe: the writer measures no tree it cannot read"]
    problems = document.get("problems")
    if not isinstance(problems, list) or not problems:
        return False, ["that run's conformance record holds no problem, so its lane failed for a reason "
                       "the record does not name — an absent or empty record cannot tell the record "
                       "drift this writer repairs from a tree that is red"]
    refused = [str(problem) for problem in problems
               if not any(str(problem).startswith(prefix) for prefix in MINE)]
    if refused:
        return False, refused
    return True, [str(problem) for problem in problems]


def load(path):
    """The record, or the one problem that stands in for it when it cannot be read."""
    try:
        with open(path, encoding="utf-8") as f:
            document = json.load(f)
    except OSError as exc:
        return None, ["no conformance record at %s (%s): the run's `selftest` failed and its own "
                      "record did not arrive, so this writer cannot tell the record drift it "
                      "repairs from a tree that is red" % (path, exc.strerror or exc)]
    except ValueError as exc:
        return None, ["%s is not JSON (%s): a record this writer cannot read is not a record it may "
                      "measure a red tree on" % (path, exc)]
    if not isinstance(document, dict):
        return None, ["%s holds a %s and not a conformance record" % (path, type(document).__name__)]
    return document, []


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--record", default="conformance-run.json",
                    help="the conformance record the refusing run's `selftest` lane wrote")
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    args = ap.parse_args(argv)

    failure = []
    document, problems = load(args.record)
    if document is not None:
        admitted, problems = admit(document)
        failure = [] if admitted else problems
    else:
        admitted = False
        failure = problems

    if args.text:
        for problem in problems:
            print(("admitted on: " if admitted else "refused on: ") + problem)
        print("the writer may measure a tree whose `selftest` failed on the record it rewrites"
              if admitted else
              "the writer refuses this tree: its `selftest` failed on something `--write` does not clear")
    else:
        print(json.dumps({"admitted": admitted, "problems": problems, "refused": failure}, indent=2))
    return 0 if admitted else 2


if __name__ == "__main__":
    sys.exit(main())
