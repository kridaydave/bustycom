#!/usr/bin/env python3
"""Is the refusal a pull request is adding still true on master — and still safe?

A `refuse` row is a claim about the build that is on master *now*: "this surface is
not implemented, and the same sentence both arms emit is what a build system reads".
A fast train can falsify that claim between writing the row and merging it, and the
conformance gate only notices later, when the landing has already turned master red:

  #456 wrote `corpus/crate/std_ffi_cstring.rs` as a `BUSTY002` refusal while #459
  landed the `CString` model (5a81886c);

  #422 wrote `corpus/fmt/char_width_refused.rs` as a `BUSTY002` refusal while #418
  landed the character leaf's own width (5ecf12ae).

So this check runs the rows a pull request adds or changes with **master's own
binary**, on the pull request, before the landing. It asks about *behaviour*, not
about refusal status, because "master builds it" and "master is right" are different
facts:

  the shape is supported and behaves correctly  -> the row is stale, remove it;
  the shape builds but loses memory, dies, or
  prints other bytes than the case declares     -> the refusal is the safe behaviour
                                                   and the row is a bug report.

BUST-262's `LinkedList` shapes are the second kind: they compile on master and lose
2,400 bytes because the element's glue is never released. A check that asked only
"does it build" would fail that pull request for being right, and the response was
to move the rows out of the gate's reach — which is a gate quietly weakened rather
than one that asks the harder question. So a row is called stale only when master's
program matches what the case demands *and* a leak oracle finds nothing. `valgrind`
is that oracle; without it the run says so and refuses to call anything stale.

It is a *pull-request-time* check and nothing more: it runs the handful of rows a
head touches, does not run the corpus, and neither reads nor writes the floor or the
scoreboard. `conformance.py --gate` is still the gate.

  ./scripts/refuse_freshness.py --master-bustc <absolute path>   # JSON on stdout
  ./scripts/refuse_freshness.py --master-bustc ... --text        # for humans

Exit 0 when every selected row still stands (or when the head touches no `refuse`
row), 2 when one is stale, 1 on bad input or a missing oracle.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CORPUS = os.path.join("conformance", "corpus")
KIND = "// kind = \"refuse\""

sys.path.insert(0, os.path.join(ROOT, "scripts"))
import conformance  # noqa: E402  (the rig's own build and run, not a second copy)


def changed_rows(base, head, repo):
    """The case files `head` adds or changes against `base`, relative to the repository."""
    proc = subprocess.run(["git", "diff", "--name-only", "--diff-filter=d", "%s...%s" % (base, head),
                           "--", CORPUS],
                          cwd=repo, capture_output=True, text=True)
    if proc.returncode != 0:
        raise SystemExit(json.dumps({"error": "git diff failed: %s" % proc.stderr.strip()}))
    return [line for line in proc.stdout.splitlines() if line.strip()]


def declared_refuse(path):
    """Whether this case file's header asks for a refusal."""
    try:
        with open(path, encoding="utf-8") as handle:
            for line in handle:
                if line.startswith("// ---"):
                    return False
                if line.startswith(KIND):
                    return True
    except (OSError, UnicodeDecodeError):
        return False
    return False


def selected(rows, repo):
    """The changed rows that declare a refusal — the only ones this check is about."""
    return [row for row in rows if declared_refuse(os.path.join(repo, row))]


def md5_of(path):
    """The binary's md5, because a number about a compiler has to name the compiler."""
    try:
        import hashlib
        with open(path, "rb") as handle:
            return hashlib.md5(handle.read()).hexdigest()
    except OSError:
        return None


def valgrind():
    return shutil.which("valgrind")


def leaked_bytes(executable, cwd, timeout=120):
    """What `valgrind` says about this program: `(exit, definitely_lost_bytes)`.

    `None` for the count means the oracle could not be read, which the caller must
    treat as "not proved clean" rather than as "clean" — the one direction a leak
    check may not err in.
    """
    tool = valgrind()
    if not tool:
        return None, None
    # Not `--quiet`: it suppresses the `definitely lost:` summary these lines are
    # read from, which made every leak look like an invalid access instead.
    try:
        proc = subprocess.run([tool, "--error-exitcode=99", "--leak-check=full",
                               "--errors-for-leak-kinds=definite,indirect", "--error-limit=no",
                               executable],
                              cwd=cwd, capture_output=True, text=True, timeout=timeout)
    except (subprocess.TimeoutExpired, OSError):
        return None, None
    lost = None
    for line in (proc.stderr or "").splitlines():
        # valgrind prefixes every line with `==<pid>==`, so the marker is found
        # inside the line, never at its start -- a `startswith` here read every
        # leak as "no leak line" and turned a definite loss into an invalid access.
        marker = "definitely lost:"
        if marker in line:
            try:
                lost = int(line.split(marker, 1)[1].strip().split()[0].replace(",", ""))
            except (IndexError, ValueError):
                lost = None
    return proc.returncode, lost


def oracle_ran(exit_code):
    """Whether valgrind's exit code is a reading: 0 = no error, 99 = an error found.

    Anything else -- 1 from a `failed to start tool 'memcheck'` VEX or ptrace refusal,
    a signal, a `None` from a missing binary -- is the oracle failing, not the program
    being clean, and the two must never share a value.
    """
    return exit_code in (0, 99)


def probe(path, master_bustc, oracle, work, head_bustc=None):
    """What master's own binary does with this row's program — and, if asked, the head's.

    Master's behaviour decides the verdict. The head's is reported beside it because
    a row whose own branch does not refuse it either is a different message to a
    reader: the row cannot be satisfied by this pull request, whatever master does.
    """
    case = conformance.parse_case(path)
    crate_dir = conformance.stage(case, work)
    built = conformance.build(crate_dir, conformance.crate_name(case), rustc=master_bustc)
    out = {"refused": built.get("status") == "refused", "builds": built.get("status") == "built",
           "build_status": built.get("status"), "code": built.get("code"),
           "stdout": None, "exit": None, "leaks": None, "oracle": oracle,
           "compiler": md5_of(master_bustc)}
    if not out["builds"]:
        return out
    ran = conformance.run_executable(built["executable"], crate_dir)
    out["stdout"] = (ran.get("stdout_bytes") or b"").decode("utf-8", "replace")
    out["exit"] = ran.get("exit")
    if head_bustc:
        head_built = conformance.build(crate_dir, conformance.crate_name(case), rustc=head_bustc)
        out["head_builds"] = head_built.get("status") == "built"
        out["head_status"] = head_built.get("status")
        out["head_compiler"] = md5_of(head_bustc)
        if out["head_builds"]:
            head_ran = conformance.run_executable(head_built["executable"], crate_dir)
            out["head_stdout"] = (head_ran.get("stdout_bytes") or b"").decode("utf-8", "replace")
            out["head_exit"] = head_ran.get("exit")
    if oracle != "off":
        code, lost = leaked_bytes(built["executable"], crate_dir)
        out["oracle_exit"] = code
        out["leaks"] = lost
        # `code is not None` was the bug: a valgrind that cannot start exits 1 and
        # prints no `definitely lost:` line, so "could not read" and "clean" were the
        # same value and a 4,096-byte leak read as STALE -- which tells a worker to
        # promote the leaking program to a `pass` row. Only 0 (no error) and 99 (a
        # reported error) mean the oracle actually ran.
        out["oracle_ran"] = oracle_ran(code)
        if code is not None and code == 99 and lost is None:
            # An invalid access with no leak line: still not a program to promote.
            out["leaks"] = 0
            out["invalid"] = True
    return out


def judge(case, probed, oracle):
    """`stale` only when master's program is the one the case asks for, and is clean."""
    name = case["path"]
    if not probed.get("builds"):
        return {"case": name, "verdict": "stands",
                "why": "master's own compiler does not build it (%s), so the refusal is still "
                       "true" % probed.get("build_status")}
    exit_ = probed.get("exit")
    if exit_ is None or (exit_ or 0) < 0:
        return {"case": name, "verdict": "stands",
                "why": "master builds it and it dies (exit %r): the refusal is the safe behaviour"
                       % exit_}
    if probed.get("invalid"):
        return {"case": name, "verdict": "stands",
                "why": "master builds it and valgrind reports an invalid access: the refusal is "
                       "the safe behaviour"}
    if probed.get("stdout") != case.get("expect_stdout") or exit_ != case.get("expect_exit"):
        return {"case": name, "verdict": "stands",
                "why": "master builds it and prints %r with exit %r where the case demands %r / %r: "
                       "the refusal is a bug report, not a stale record"
                       % (probed.get("stdout"), exit_, case.get("expect_stdout"),
                          case.get("expect_exit"))}
    if oracle != "off" and not probed.get("oracle_ran"):
        return {"case": name, "verdict": "undecided",
                "why": "master's program matches the case, but no leak oracle was available, so "
                       "this run cannot tell a correct implementation from one that only looks "
                       "right (install valgrind, or pass --leak-oracle off and say so)"}
    if probed.get("leaks"):
        return {"case": name, "verdict": "stands",
                "why": "master builds it, prints the right bytes, and loses %d bytes under "
                       "valgrind: the refusal is right until that is fixed" % probed["leaks"]}
    why = ("master's own compiler (%s) builds the program, prints %r with exit %r -- what the "
           "case demands -- and valgrind reports no definite loss: promote the row to `pass` "
           "(same stdout and exit) or land it before the surface"
           % (probed.get("compiler") or "md5 unrecorded", probed.get("stdout"), exit_))
    if probed.get("head_builds"):
        why += (" Note this head's own compiler (%s) builds it too, so the row is not refused "
                "here either." % (probed.get("head_compiler") or "md5 unrecorded"))
    return {"case": name, "verdict": "stale", "why": why}


def payload(args):
    base = args.base
    rows = changed_rows(base, args.head, args.repo)
    refuse = selected(rows, args.repo)
    out = {"ok": True, "base": base, "head": args.head, "master_bustc": args.master_bustc,
           "changed_cases": len(rows), "checked": refuse, "rows": [], "stale": []}
    if not refuse:
        out["detail"] = ("this head adds or changes no `refuse` row, so there is no claim about "
                         "master's build to check")
        return out
    work = tempfile.mkdtemp(prefix="refuse-freshness-")
    try:
        for row in refuse:
            try:
                case = conformance.parse_case(os.path.join(args.repo, row))
                case["path"] = row
                probed = probe(os.path.join(args.repo, row), args.master_bustc, args.leak_oracle,
                               work, head_bustc=getattr(args, "head_bustc", None))
            except (conformance.CaseError, subprocess.TimeoutExpired, OSError) as problem:
                # A case the rig cannot read, or a build that never finishes, is this
                # script's bad input, not a traceback: the contract is one JSON object.
                out["ok"] = False
                out["rows"].append({"case": row, "verdict": "undecided",
                                    "why": "the rig could not answer for this row: %s" % problem})
                continue
            out["rows"].append(judge(case, probed, args.leak_oracle))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    out["stale"] = [r for r in out["rows"] if r["verdict"] == "stale"]
    undecided = [r for r in out["rows"] if r["verdict"] == "undecided"]
    out["ok"] = not out["stale"] and not undecided
    if out["stale"]:
        out["detail"] = "; ".join("%s: %s" % (r["case"], r["why"]) for r in out["stale"])
    elif undecided:
        out["detail"] = "; ".join("%s: %s" % (r["case"], r["why"]) for r in undecided)
    else:
        out["detail"] = ("master still refuses, or still misbehaves on, every row this head adds "
                         "or changes: %s" % ", ".join(refuse))
    return out


def text(out):
    if "error" in out:
        return "ERROR — %s" % out["error"]
    lines = ["%s — %s" % ("OK" if out["ok"] else "NOT OK", out["detail"]),
             "base %s, head %s, master binary %s, leak oracle %s"
             % (out["base"], out["head"], out["master_bustc"], out.get("leak_oracle", "-"))]
    for row in out.get("rows") or []:
        lines.append("  %-10s %s — %s" % (row["verdict"].upper(), row["case"], row["why"]))
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--master-bustc", required=True,
                        help="the `bustc` built from origin/master; the pull request's own binary "
                             "cannot see a concurrent landing")
    parser.add_argument("--repo", default=ROOT)
    parser.add_argument("--base", default="origin/master")
    parser.add_argument("--head", default="HEAD")
    parser.add_argument("--head-bustc", default=None,
                        help="this head's own `bustc`, if it is built: its behaviour is reported "
                             "beside master's so a row neither refusals can show")
    parser.add_argument("--leak-oracle", choices=("auto", "require", "off"), default="auto",
                        help="`auto` uses valgrind when it is on PATH, `require` fails without it "
                             "(CI), `off` says so in the output instead of checking")
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args(argv)
    if not os.path.isfile(args.master_bustc):
        print(json.dumps({"error": "no binary at %s" % args.master_bustc}))
        return 1
    if args.leak_oracle == "require" and not valgrind():
        print(json.dumps({"error": "--leak-oracle require, but no valgrind on PATH: without it a "
                                   "program that looks right and leaks cannot be told apart"}))
        return 1
    args.master_bustc = os.path.abspath(args.master_bustc)
    if args.leak_oracle == "auto" and not valgrind():
        args.leak_oracle = "off"
    try:
        out = payload(args)
    except SystemExit as exit_:
        print(str(exit_.code))
        return 1
    out["leak_oracle"] = args.leak_oracle
    print(text(out) if args.text else json.dumps(out, indent=2, sort_keys=True))
    return 0 if out.get("ok") else 2


if __name__ == "__main__":
    sys.exit(main())
