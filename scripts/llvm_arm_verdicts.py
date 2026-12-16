#!/usr/bin/env python3
"""The bars the LLVM arm's corpus record is held to, and their own self-test.

`scripts/conformance.py --run` is a recording, not a verdict: it exits 0 on a
failing case. The `in-process` job's two arms are the only place the corpus is
assembled by the LLVM backend, so this is where the record becomes a verdict, and
it holds two clauses, both keyed by case:

* **No `failed` row outside `conformance/llvm-backend-known-failures.txt`.** That
  file names the case, the corpus's verdict reason and the signature — the
  diagnostic code when the build refused, the signal when a program the build
  produced died — and it is ratcheted both ways: an unlisted failure is red, a
  listed case failing with a different signature is red, and a listed case that
  stops failing is red until its line is removed.

* **No `kind = "pass"` row that comes back `refused`**, unless the case is allowed
  to be refused — by master's floor (`conformance/floor.json`'s `refused_exempt`,
  the writer's list of pass-cases any build may decline) or by
  `conformance/llvm-backend-refusal-ceiling.txt`, the LLVM backend's own ceiling.
  A refusal lands in the *refused* tally, which no floor reads, so without this
  clause a backend can quietly decline programs the corpus says it must compile and
  the lane still reports green. That is the shape a lane of this kind has to close:
  a refusal looks like a result, and the user gets no program. A ceiling entry the
  arm stops refusing is red until its line is removed, so the allowance can only
  shrink. A ceiling entry's code must be `BUSTY002`, the surface code: `BUSTY001`
  is an internal invariant, so a ceiling that named it would file a compiler bug as
  a result. A record row whose `kind` is missing or unknown is red rather than
  exempt, because a row with no kind cannot be held to this clause at all.

The floor is read out of git (master's copy, because a branch's is its base's) and
the two lists are read from the tree (a branch that fixes a case removes its line
in the same commit, and one that deletes a line without fixing it leaves the case
failing, which the first clause catches).

`--mutate` feeds doctored records through both clauses and requires every one of
them to fire, so a clause that has stopped matching anything cannot pass as a
green arm.
"""
import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
KNOWN = "conformance/llvm-backend-known-failures.txt"
CEILING = "conformance/llvm-backend-refusal-ceiling.txt"
FLOOR = "conformance/floor.json"
KINDS = ("pass", "refuse", "error")
SURFACE_CODE = "BUSTY002"


def floor_revision(explicit=None, master="origin/master", root=ROOT):
    """The revision whose floor this head is held to.

    A branch is held to the tree it **forked from**, not to a master that may have moved
    under it. A branch holding fewer cases than its own base is a shrink; a branch holding
    fewer than a newer master is simply behind, and calling that "not a verdict on the
    corpus" asks its author to rebase and re-run for a change that touches neither.

    A pull request's merge ref fixes that tree as its first parent, so `HEAD^1` is read
    first: `merge-base(origin/master, HEAD)` is the fork point only while the fetch that
    produced this checkout is at least as new as the merge ref, and a fetch *older* than
    it names a revision behind the base — the weaker bar the conformance gate refuses as
    `stale_base_problems`, wearing the same name. The merge-base below remains the answer
    for a checkout that is not a merge ref.

    The protection is unchanged where it matters: the landing is judged on the merge ref,
    where the assembled corpus is the merged tree's, and the writer still owns the numbers.
    """
    if explicit:
        return explicit

    def rev(name):
        done = subprocess.run(["git", "rev-parse", "--verify", "--quiet", name],
                              cwd=root, capture_output=True, text=True)
        return done.stdout.strip() if done.returncode == 0 else None

    if rev("HEAD^2") is not None and rev("HEAD^1"):
        return rev("HEAD^1")
    result = subprocess.run(["git", "merge-base", master, "HEAD"], cwd=root, capture_output=True, text=True)
    base = (result.stdout or "").strip()
    return base or master


def master_text(path, ref):
    """One file as <ref> holds it, read out of git rather than the tree."""
    result = subprocess.run(["git", "show", "%s:%s" % (ref, path)], cwd=ROOT,
                            capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit("%s:%s cannot be read (%s): this clone needs %s fetched, because the bars a "
                         "branch is held to are master's"
                         % (ref, path, (result.stderr or "").strip().splitlines()[0] if result.stderr.strip()
                            else "no such revision", ref))
    return result.stdout


def entries(text, fields):
    """One tuple per non-comment line, after its case."""
    out = {}
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) != fields + 1:
            raise SystemExit("%r names %d fields and its format has %d" % (line, len(parts), fields + 1))
        out[parts[0]] = tuple(parts[1:])
    return out


def load_known(text):
    """case -> (reason, signature)."""
    return entries(text, 2)


def load_ceiling(text):
    """case -> (code,)."""
    return entries(text, 1)


def signature(row):
    busty = row.get("busty") or {}
    if busty.get("status") == "refused":
        return "code:%s" % busty.get("code")
    return "exit:%s" % busty.get("exit")


def check(record, known, exempt, ceiling, min_cases):
    problems = []
    totals = record.get("totals") or {}
    if totals.get("cases", 0) < min_cases:
        problems.append("the corpus assembled %d cases, fewer than the floor of the tree it forked from (%d): "
                        "this run is not a verdict on the corpus" % (totals.get("cases", 0), min_cases))

    for case, (code,) in ceiling.items():
        # A ceiling is the backend declining a surface, so its code is the surface
        # code. `BUSTY001` is an internal invariant — a compiler bug — and a ceiling
        # that named it would file the bug as a result the floor counts.
        if code != SURFACE_CODE:
            problems.append("%s names %s in %s: a ceiling is only ever the surface code %s, and this would "
                            "allow a compiler bug through as a ceiling"
                            % (case, code, CEILING, SURFACE_CODE))

    failed = set()
    ceilings_refused = set()
    for row in record.get("cases") or []:
        case = row.get("case", "")
        # A row with no kind cannot be held to the pass-case clause, and silently
        # skipping it would retire the clause for every row that lost its kind.
        if row.get("kind") not in KINDS:
            problems.append("%s has no usable kind (%r): a row with no kind cannot be held to the "
                            "refusal clause, so it is an error rather than a silent exemption"
                            % (case, row.get("kind")))
        if row.get("verdict") == "failed":
            failed.add(case)
            got = (row.get("reason") or "", signature(row))
            if case not in known:
                problems.append("%s fails (%s) and is not a known LLVM-backend failure: %s"
                                % (case, got[0], row.get("detail") or row.get("refusal") or ""))
            elif known[case] != got:
                problems.append("%s fails as %s, but %s says %s"
                                % (case, got, KNOWN, known[case]))
        elif row.get("kind") == "pass" and row.get("verdict") == "refused":
            code = (row.get("busty") or {}).get("code")
            allowed = exempt.get(case) or (ceiling.get(case) or (None,))[0]
            if allowed is None:
                problems.append("%s is a `pass` case and the LLVM backend refused it with %s: the "
                                "corpus says this program must compile, and a refusal lands in the "
                                "refused tally no floor reads" % (case, code))
            elif allowed and allowed != code:
                problems.append("%s may be refused under %s and was refused under %s"
                                % (case, allowed, code))
            if case in ceiling:
                ceilings_refused.add(case)

    for case in sorted(set(known) - failed):
        problems.append("%s is listed as a known LLVM-backend failure and passed: remove its line "
                        "from %s" % (case, KNOWN))
    for case in sorted(set(ceiling) - ceilings_refused):
        problems.append("%s is listed as a refusal the LLVM backend makes and this run did not "
                        "refuse it: remove its line from %s" % (case, CEILING))
    return problems


def report(record_path, problems, totals):
    print("%s: %d cases, %d passed, %d refused, %d failed"
          % (record_path, totals.get("cases", 0), totals.get("passed", 0),
             totals.get("refused", 0), totals.get("failed", 0)))
    for problem in problems:
        print("::error::%s" % problem)


def row(case, verdict, kind="pass", status="ran", code=None, exit_code=0, reason=None):
    return {"case": case, "kind": kind, "verdict": verdict, "reason": reason,
            "busty": {"status": status, "code": code, "exit": exit_code}}


def mutate():
    """Feed doctored records through both clauses; every one must be caught."""
    known = {"c/fails.rs": ("wrong-code", "code:BUSTY001")}
    exempt = {"c/exempt.rs": "BUSTY002"}
    ceiling = {"c/ceiling.rs": (SURFACE_CODE,)}
    base = {"totals": {"cases": 10, "passed": 8, "refused": 1, "failed": 1},
            "cases": [row("c/fails.rs", "failed", status="refused", code="BUSTY001", exit_code=None, reason="wrong-code"),
                      row("c/exempt.rs", "refused", status="refused", code="BUSTY002", exit_code=None),
                      row("c/ceiling.rs", "refused", status="refused", code="BUSTY002", exit_code=None),
                      row("c/ok.rs", "passed")]}
    trials = []

    def trial(name, record, expected, ceiling_list=None, known_list=None):
        problems = check(record, known if known_list is None else known_list, exempt,
                         ceiling if ceiling_list is None else ceiling_list, 5)
        hit = any(expected in problem for problem in problems)
        trials.append((name, hit, problems))

    trial("a clean record passes", base, None)
    extra = json.loads(json.dumps(base))
    extra["cases"].append(row("c/new.rs", "failed", status="refused", code="BUSTY001", exit_code=None, reason="wrong-code"))
    trial("a failure that is not on the list", extra, "c/new.rs fails")
    differs = json.loads(json.dumps(base))
    differs["cases"][0]["busty"]["code"] = "BUSTY002"
    trial("a listed case failing differently", differs, "c/fails.rs fails as")
    healed = json.loads(json.dumps(base))
    healed["cases"][0] = row("c/fails.rs", "passed")
    trial("a listed case that stopped failing", healed, "c/fails.rs is listed as a known")
    refused = json.loads(json.dumps(base))
    refused["cases"].append(row("c/quietly_refused.rs", "refused", status="refused", code="BUSTY002", exit_code=None))
    trial("a pass case refused without an exemption", refused, "c/quietly_refused.rs is a `pass` case")
    wrong_code = json.loads(json.dumps(base))
    wrong_code["cases"][1]["busty"]["code"] = "BUSTY001"
    trial("an allowed case refused under another code", wrong_code, "c/exempt.rs may be refused under")
    short = json.loads(json.dumps(base))
    short["totals"]["cases"] = 3
    trial("a corpus smaller than the floor", short, "fewer than the floor of the tree it forked from")
    healed_ceiling = json.loads(json.dumps(base))
    healed_ceiling["cases"][2] = row("c/ceiling.rs", "passed")
    trial("a ceiling the arm stopped refusing", healed_ceiling, "c/ceiling.rs is listed as a refusal")
    bug_ceiling = json.loads(json.dumps(base))
    bug_ceiling["cases"].append(row("c/bug.rs", "refused", status="refused", code="BUSTY001", exit_code=None))
    trial("a ceiling that names the internal invariant", bug_ceiling, "c/bug.rs names BUSTY001",
          ceiling_list={"c/ceiling.rs": (SURFACE_CODE,), "c/bug.rs": ("BUSTY001",)})
    kindless = json.loads(json.dumps(base))
    no_kind = row("c/kindless.rs", "refused", status="refused", code=SURFACE_CODE, exit_code=None)
    del no_kind["kind"]
    kindless["cases"].append(no_kind)
    trial("a refused row with no kind", kindless, "c/kindless.rs has no usable kind")

    caught = 0
    for name, hit, problems in trials:
        clean = name == "a clean record passes"
        ok = (not problems) if clean else hit
        print("%s %s" % ("ok  " if ok else "MISS", name))
        if not ok:
            for problem in problems:
                print("      %s" % problem)
        caught += 1 if ok else 0
    print("%d trials, %d as expected" % (len(trials), caught))
    return 0 if caught == len(trials) else 2


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("records", nargs="*", help="the LLVM arm's `--run` records")
    parser.add_argument("--known-list", default=KNOWN)
    parser.add_argument("--ceiling-list", default=CEILING)
    parser.add_argument("--floor-ref", default=None,
                        help="the revision whose floor this head is held to (default: this branch's merge base "
                             "with origin/master, so a master that moved under the branch is not mistaken for a "
                             "shrink; the landing is judged on the merge ref regardless)")
    parser.add_argument("--mutate", action="store_true", help="prove every clause can fire, then exit")
    args = parser.parse_args(argv)

    with open(os.path.join(ROOT, args.known_list), encoding="utf-8") as f:
        known = load_known(f.read())
    with open(os.path.join(ROOT, args.ceiling_list), encoding="utf-8") as f:
        ceiling = load_ceiling(f.read())
    floor = json.loads(master_text(FLOOR, floor_revision(args.floor_ref)))
    exempt = {entry["case"]: entry.get("code") for entry in floor.get("refused_exempt") or []}
    min_cases = floor.get("min_cases", 0)

    if args.mutate:
        return mutate()
    if not args.records:
        parser.error("no record to check (or pass --mutate)")

    problems = 0
    for path in args.records:
        with open(path, encoding="utf-8") as f:
            record = json.load(f)
        found = check(record, known, exempt, ceiling, min_cases)
        report(path, found, record.get("totals") or {})
        problems += len(found)
    print("%d known LLVM-backend failure(s), %d refusal(s) master allows, %d ceiling case(s), %d problem(s)"
          % (len(known), len(exempt), len(ceiling), problems))
    return 0 if not problems else 1


if __name__ == "__main__":
    sys.exit(main())
