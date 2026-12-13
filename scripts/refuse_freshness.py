#!/usr/bin/env python3
"""Does master already compile the refusal a pull request is adding?

A `refuse` row is a claim about the build that is on master *now*: "this surface is
not implemented, and the same sentence both arms emit is what a build system reads".
A fast train can falsify that claim between the moment the row is written and the
moment it merges, and the conformance gate only notices later, when the landing has
already turned master red:

  #456 wrote `corpus/crate/std_ffi_cstring.rs` as a `BUSTY002` refusal while #459
  landed the `CString` model (5a81886c);

  #422 wrote `corpus/fmt/char_width_refused.rs` as a `BUSTY002` refusal while #418
  landed the character leaf's own width (5ecf12ae).

In both cases the row was already false on the merge ref it was about to land onto,
and one cheap run of those rows with **master's own binary** says so on the pull
request instead of on the tree. That is this script: it takes the `refuse` rows the
pull request adds or changes, runs them through the ordinary conformance rig with the
binary built from `origin/master`, and fails when a row that claims "not implemented"
is one master already compiles and matches rustc.

It is a *pull-request-time* check and nothing more: the gate is still the thing that
holds the corpus, the floor and the scoreboard, and this neither replaces it nor
strengthens it. A row it does not select, or a surface nobody declared yet, is still
the gate's business.

  ./scripts/refuse_freshness.py --master-bustc <absolute path>   # JSON on stdout
  ./scripts/refuse_freshness.py --master-bustc ... --text        # for humans

Exit 0 when every selected row is still refused by master (or when the pull request
touches no `refuse` row at all), 2 when one of them is already stale, 1 on bad input.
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


def stage(rows, repo, area):
    """A corpus of just these rows, laid out by category because the rig names cases by it."""
    for row in rows:
        relative = os.path.relpath(row, CORPUS)
        destination = os.path.join(area, relative)
        os.makedirs(os.path.dirname(destination), exist_ok=True)
        shutil.copy(os.path.join(repo, row), destination)
    return area


def stale_rows(rows, repo, master_bustc):
    """The rows master's own compiler already builds and matches — the refusal is outgrown."""
    area = tempfile.mkdtemp(prefix="refuse-freshness-")
    try:
        stage(rows, repo, area)
        proc = subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "conformance.py"),
                               "--run", "--corpus", area, "--bustc", master_bustc, "--json"],
                              cwd=repo, capture_output=True, text=True)
        try:
            artifact = json.loads(proc.stdout)
        except ValueError:
            raise SystemExit(json.dumps({"error": "the rig returned no artifact: %s"
                                                  % (proc.stderr.strip() or proc.stdout.strip())[-400:]}))
        stale = []
        for row in artifact.get("cases") or []:
            if not row.get("promote"):
                continue
            stale.append({"case": os.path.join(CORPUS, os.path.relpath(row["case"], area)),
                          "stdout": (row.get("busty") or {}).get("stdout"),
                          "exit": (row.get("busty") or {}).get("exit")})
        return stale
    finally:
        shutil.rmtree(area, ignore_errors=True)


def payload(args):
    base = args.base
    rows = changed_rows(base, args.head, args.repo)
    refuse = selected(rows, args.repo)
    out = {"ok": True, "base": base, "head": args.head, "master_bustc": args.master_bustc,
           "changed_cases": len(rows), "checked": refuse, "stale": []}
    if not refuse:
        out["detail"] = ("this head adds or changes no `refuse` row, so there is no claim about "
                         "master's build to check")
        return out
    out["stale"] = stale_rows(refuse, args.repo, args.master_bustc)
    if out["stale"]:
        out["ok"] = False
        out["detail"] = ("%s: master's own compiler already builds and matches this row, so the "
                         "refusal it declares is outgrown — make it a `pass` row (with the same "
                         "stdout and exit) or land it before the model"
                         % ", ".join(item["case"] for item in out["stale"]))
    else:
        out["detail"] = ("master still refuses every row this head adds or changes: %s"
                         % ", ".join(refuse))
    return out


def text(out):
    if "error" in out:
        return "ERROR — %s" % out["error"]
    lines = ["%s — %s" % ("OK" if out["ok"] else "STALE", out["detail"]),
             "base %s, head %s, master binary %s" % (out["base"], out["head"], out["master_bustc"])]
    for item in out["stale"]:
        lines.append("  %s prints %r and exits %r on master"
                     % (item["case"], item["stdout"], item["exit"]))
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
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args(argv)
    if not os.path.isfile(args.master_bustc):
        print(json.dumps({"error": "no binary at %s" % args.master_bustc}))
        return 1
    args.master_bustc = os.path.abspath(args.master_bustc)
    try:
        out = payload(args)
    except SystemExit as exit_:
        print(str(exit_.code))
        return 1
    print(text(out) if args.text else json.dumps(out, indent=2, sort_keys=True))
    return 0 if out.get("ok") else 2


if __name__ == "__main__":
    sys.exit(main())
