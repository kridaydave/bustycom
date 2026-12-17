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
its union, a record that names a case the corpus lost: refused, each one by name.

**A run that wrote no record at all is the other half of the same loop, and it is the
one that stopped the writer on 17 Dec.** The conformance lane only runs if the step
before it passes, and on a master whose floor or corpus page lags its corpus the step
before it is `check_derived.py --check`, which is red on exactly that. So the lane is
skipped, so no record arrives, so the writer is refused, so the lag that reddens the
step before it is the lag nothing can repair — the loop this file exists to break,
one step further in. The evidence that the redness is the record, in that case, is the
gate the writer runs itself: `check_derived.py --writer-input` accepts a tree whose
floor rungs and corpus page are behind, because the writer's own next steps write
them, and refuses a tree whose five files disagree with their generators in any other
way. `--handed-gate` is that gate's exit code, so an absent record is admitted only
on a tree this writer has gated and accepted, and a record that arrived is still
judged on the record alone.

What an absent record cannot tell — a lane that never ran for a reason that is not the
record — is the same doubt a cancelled run's measurement carries, and it is stated in
the pull request body rather than hidden: `--verdict-out` writes the word the publisher
should use, `failure` when a record was read and `unrecorded` when it was not.

    ./scripts/derive_admit.py --record conformance-run.json
    {"admitted": true, "problems": [...]}

Exit 0 when the tree may be measured, 2 when it may not.
"""

import argparse
import json
import sys

import conformance

# The prefixes of the rules `--write` is the answer to: `record_covers_corpus`,
# `reference_problems` and the two stale-exemption findings, all in scripts/conformance.py.
# `harness/tests/test_derive_admit.py` builds each message from that module and requires this
# file to admit it, so a rule reworded on the other side fails there instead of turning into a
# silent refusal here.
#
# A stale exemption is `--write`'s for the same reason the record count is: `gate_of` refuses
# an entry whose case no longer fails as it was exempted for, and `retire_dead_exemptions` is
# the writer's own step that removes it beside the `min_passed` raise. Its docstring names the
# loop this closes — "the landing which makes an exempted case pass reddens the write that
# would raise the rung over it" — and refusing the tree for it re-formed that loop one rule
# further along: `#1325`'s `println!()` arm made `slice/empty_println.rs` pass, the entry that
# exempts it went stale, and no cut could be admitted to retire it.
MINE = ("the corpus at ", "the reference compiler here is ",
        "the exemption for ", "the refusal exemption for ")

# The third rule is a sentence with the case's path in front of it, so it is matched on
# its tail instead of its prefix: a `refuse` row that passes now. `--write` is the answer
# here too — `promote_outgrown` rewrites the case file from the observation the run took —
# and refusing it was the last leg of the cycle that kept every cut from running: master's
# `selftest` went red on the outgrown row, the writer declined the red tree for it, and the
# row could only be promoted by the writer. The tail is imported rather than copied, so
# this file cannot drift from the rule it recognises.
MINE_TAIL = conformance.promotion_reason("").lstrip()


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
               if not any(str(problem).startswith(prefix) for prefix in MINE)
               and not str(problem).endswith(MINE_TAIL)]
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
    ap.add_argument("--handed-gate", type=int, default=None,
                    help="the exit code this writer's own `check_derived.py --writer-input` returned on the tree it "
                         "was handed: with no record at all, that gate is the evidence the redness is the record "
                         "the next steps rewrite")
    ap.add_argument("--verdict-out",
                    help="write the word the publisher should put in the pull request body: `failure` when a record "
                         "was read, `unrecorded` when none arrived")
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    args = ap.parse_args(argv)

    failure = []
    ground = "record"
    document, problems = load(args.record)
    if document is not None:
        admitted, problems = admit(document)
        failure = [] if admitted else problems
    elif args.handed_gate == 0:
        # No record arrived and this writer gated the tree itself. Both halves are
        # needed: the gate is what says the tree's remaining redness is the record the
        # next steps write, and its own exit code is what says it agreed.
        admitted = True
        ground = "handed-tree"
        problems = ["no conformance record arrived, and `check_derived.py --writer-input` accepted the tree this "
                    "writer was handed (exit 0): the redness is the record these steps rewrite"]
    else:
        admitted = False
        if args.handed_gate is not None:
            problems = problems + ["and `check_derived.py --writer-input` refused this tree (exit %d), so the "
                                   "redness is not only the record" % args.handed_gate]
        failure = problems

    if args.verdict_out:
        with open(args.verdict_out, "w", encoding="utf-8") as f:
            f.write("unrecorded\n" if ground == "handed-tree" else "failure\n")

    if args.text:
        for problem in problems:
            print(("admitted on: " if admitted else "refused on: ") + problem)
        print("the writer may measure a tree whose `selftest` failed on the record it rewrites"
              if admitted else
              "the writer refuses this tree: its `selftest` failed on something `--write` does not clear")
    else:
        print(json.dumps({"admitted": admitted, "ground": ground, "problems": problems,
                          "refused": failure}, indent=2))
    return 0 if admitted else 2


if __name__ == "__main__":
    sys.exit(main())
