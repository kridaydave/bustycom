#!/usr/bin/env python3
"""Land the files `derive` wrote: on master if master takes them, else in one PR.

The writer is the push job, and master is a protected branch: a push made with the
default `GITHUB_TOKEN` cannot satisfy the required checks, so `git push origin master`
answers

    remote: error: GH006: Protected branch update failed for refs/heads/master.
    remote: - 2 of 2 required status checks are expected.

Leaving that as a red job made every master run read red while the numbers on the page
were correct, so the job now has a second, ordinary way to land them: commit them to
`capy/derive` and open the pull request that any other change would open. The direct
push stays the first attempt — the day the bot gets a bypass, the fallback goes
dormant without a code change — and the fallback is idempotent: an open derive pull
request is updated rather than joined by a second one.

Two lines are never the same line: this prints `pushed to master` only when the remote
branch is the commit it made, and `opened PR #N` / `updated PR #N` only when GitHub
answered with that number. A run that landed nothing exits non-zero.

    ./scripts/derive_publish.py --write write.json --corpus corpus.json --floors floors.json

Exit 0 when the files are on master or on a branch with a pull request naming them, 2
when neither happened.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

# What the writer writes, in the three groups its reports speak for. A group's paths
# are reverted when its step said nothing moved, because every run restamps `host` and
# `measured_at` and `git diff` is therefore never quiet.
FILES = ("conformance/scoreboard.json", "conformance/floor.json", "README.md",
         "compiler/corpus/floor.tsv", "compiler/corpus/README.md", "distance/floor.json")

# The corpus's own record of what the compiler grew into. It travels with a promotion,
# because the row is the sentence explaining the header the writer just flipped, and
# because a branch that wrote it would conflict with every other branch that did.
RECORD = "compiler/corpus/promotions.tsv"

BRANCH = "capy/derive"
SUBJECT = "chore(derived): re-measure the conformance corpus and raise the floors"


def said(path, key, default=None):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f).get(key, default)
    except (OSError, ValueError):
        return default


def groups(write="write.json", corpus="corpus.json", floors="floors.json", census="census.json"):
    """Which of the four groups moved, from the reports the steps before this wrote.

    The census is its own group and its own measurement: it is raised from the artifact
    the `census` lane published for this landing (`scripts/crate_census.py --write
    --as-writer`), not from anything this job measured, so it moves when that lane found
    a crate the floor does not name and not otherwise. A group that did not move is
    reverted, which is what keeps one landing's floor raise out of the next landing's
    commit.
    """
    return [
        (["conformance/scoreboard.json", "conformance/floor.json", "README.md"],
         said(write, "changed", False) is True),
        (["compiler/corpus/README.md"], said(corpus, "written") is not None),
        (["compiler/corpus/floor.tsv"], said(floors, "raised", False) is True),
        (["distance/floor.json"], said(census, "raised", False) is True),
    ]


def shell_runner(cwd=None):
    def run(argv):
        done = subprocess.run(argv, cwd=cwd or ROOT, capture_output=True, text=True)
        return done.returncode, (done.stdout or "") + (done.stderr or "")
    return run


def one_line(output):
    return " ".join(line for line in output.splitlines() if line.strip())[:400]


def behind(output):
    """Whether git refused because master is ahead of this commit, or for another reason.

    Two refusals read the same in a job log and mean opposite things. A landing that
    arrived while this run measured leaves the commit *behind* master, and git answers
    `non-fast-forward` / `fetch first` before branch protection is ever consulted. A
    `GITHUB_TOKEN` on a protected branch gets `GH006` whenever it is refused, ahead or
    behind, and no amount of re-stacking changes that. Only the first is a race this
    run can lose twice without anything being wrong with it.
    """
    return "non-fast-forward" in output or "fetch first" in output


def record_target(run, branch=BRANCH):
    """The writer's open pull request: `(number, head sha)`, or None when there is none.

    None also answers "it could not be read", because the two are decided the same way:
    a writer that cannot see an open record does what it always did and publishes. `gh`
    prints JSON on request and the shapes this cares about are two fields; anything else
    — no `gh`, no token, a rate limit, an answer that is not JSON — is not a reason to
    withhold a measurement.
    """
    code, out = run(["gh", "pr", "list", "--head", branch, "--state", "open",
                     "--json", "number,headRefOid"])
    if code != 0:
        return None
    try:
        rows = json.loads(out)
    except ValueError:
        return None
    if not isinstance(rows, list) or not rows or not isinstance(rows[0], dict):
        return None
    number, head = rows[0].get("number"), rows[0].get("headRefOid")
    if not number or not head:
        return None
    return str(number), str(head)


def concluded(run, number):
    """What the two required checks have said on a pull request's head, in one line."""
    code, out = run(["gh", "pr", "checks", str(number), "--json", "name,state"])
    if code != 0:
        return "its gate could not be read"
    try:
        rows = json.loads(out)
    except ValueError:
        return "its gate could not be read"
    seen = {row.get("name"): row.get("state") for row in rows or [] if isinstance(row, dict)}
    if not seen:
        return "no check has reported on its head yet"
    return ", ".join("%s %s" % (name, seen.get(name, "absent")) for name in ("selftest", "memory"))


def restack(run, note, master="master"):
    """Re-apply this run's one commit on the master as it stands; return that base or "".

    A measurement is ten minutes and master took twenty landings in one eight-hour
    window, so the commit this run makes is behind the master it asks to enter nearly
    every time. `--onto`, not a merge: the five files are one commit of generated
    artifacts describing the tree just measured, so replaying that commit is the whole
    of it, while merging master into it keeps a history nobody reads and a second
    commit that is not the measurement. A conflict is a landing that carried these same
    five files — a merged derive pull request — and there is nothing honest to resolve
    there: that is a reason to take the pull request door, not to write a merge by hand.
    """
    code, out = run(["git", "fetch", "--no-tags", "origin", master])
    if code != 0:
        note("cannot fetch origin %s to re-apply this run's commit on it: %s" % (master, one_line(out)))
        return ""
    code, out = run(["git", "rev-parse", "origin/" + master])
    fresh = out.strip().splitlines()[-1] if code == 0 and out.strip() else ""
    code, out = run(["git", "rebase", "--onto", "origin/" + master, "HEAD^", "HEAD"])
    if code != 0:
        run(["git", "rebase", "--abort"])
        note("this run's commit does not re-apply on the master as it stands: %s" % one_line(out))
        return ""
    return fresh


def publish(run, note, subject=SUBJECT, branch=BRANCH, moved=None, run_url=None, root=None,
            built="artifact", verdict="success", promoted=(), retired=()):
    """Land the derived files and say which door they went through.

    `run(argv)` returns `(returncode, output)`; `note(line)` writes one line to the
    job summary. Both are injected so this can be tested without git, GitHub or a
    compiler — the two paths a derived file can take are the whole of it. `root` is
    where the files live; it defaults to this checkout and exists so a test can point
    the fallback at a directory of its own. A test that let it write into the
    repository emptied the committed artifacts and failed nine derived-gate tests
    behind it, which is this argument's whole reason.
    """
    root = ROOT if root is None else root
    moved = groups() if moved is None else moved
    # On the row, before anything else: which path produced the binary. A refresh measured
    # with a build this job made is a measurement, and the one thing it must not look like
    # is a run whose gate passed.
    if built == "self":
        note("measured with a build made here: the run that would have handed one over was cancelled")
    elif verdict != "success":
        note("measured with the artifact of a run whose `selftest` never concluded: no verdict inherited")
    for paths, changed in moved:
        if not changed:
            run(["git", "checkout", "--"] + paths)
    # The five, plus every corpus case this run promoted: a `refuse` row the compiler
    # outgrew is a `pass` row now, and the commit that raises `min_passed` over it is the
    # same commit that says so in the case's header.
    saved = list(FILES) + ([RECORD] if promoted else [])
    files = saved + [path for path in promoted if path not in saved]
    if promoted:
        note("promoted %d row(s) the compiler outgrew: %s" % (len(promoted), ", ".join(promoted)))
    if retired:
        note("retired %d stale exemption(s) the run measured dead: %s" % (len(retired), ", ".join(retired)))
    # Scoped to that set: a working tree carrying someone else's untracked scratch is not a
    # measurement that moved, and asking about all of it would make this commit an empty
    # change or, worse, treat scratch as the writer's work.
    code, out = run(["git", "status", "--porcelain", "--"] + files)
    if code != 0:
        note("::error::git status failed: " + out.strip()[:400])
        return 2
    if not out.strip():
        note("nothing moved: master is what this run measured")
        return 0

    code, out = run(["git", "rev-parse", "HEAD"])
    measured = out.strip().splitlines()[-1] if code == 0 and out.strip() else ""

    run(["git", "config", "user.name", "github-actions[bot]"])
    run(["git", "config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com"])
    code, out = run(["git", "add"] + files)
    if code != 0:
        note("::error::git add failed: " + out.strip()[:400])
        return 2
    code, out = run(["git", "commit", "-m", subject])
    if code != 0:
        note("::error::git commit failed: " + out.strip()[:400])
        return 2
    code, out = run(["git", "rev-parse", "HEAD"])
    head = out.strip().splitlines()[-1] if out.strip() else ""

    # The direct door. It stays first so a bypass, if it ever exists, needs no code
    # change: the fallback below is what happens on the ordinary day when it does not.
    # `HEAD:master`, not `master`: the rehearsal runs on a branch, where there is no
    # local branch called master, and a missing refspec would be refused for the wrong
    # reason. This asks master the real question in both cases.
    code, out = run(["git", "push", "origin", "HEAD:master"])
    if code == 0:
        code, ref = run(["git", "ls-remote", "origin", "refs/heads/master"])
        if code == 0 and ref.split("\t")[0].strip() == head:
            note("pushed to master (%s)" % head[:9])
            return 0
        note("::error::the push reported success and master is not this commit "
             "(master=%r, head=%r)" % (ref.strip().split("\t")[0] if ref.strip() else "", head))
        return 2
    refusal = one_line(out)
    base = measured
    # The race, once. A measurement takes ten minutes and master takes landings the
    # whole time, so `non-fast-forward` is the ordinary answer to this push and it says
    # nothing about the token: the commit is behind, not refused. Re-applied on the
    # master as it holds now and asked again, which is the difference between "master
    # moved" and "master will not take a bot's push" -- and if it is the second, the
    # pull request below is the door and the retry cost one fetch.
    if behind(out):
        note("master moved during this measurement (%s); re-applying this run's commit on it" % refusal)
        fresh = restack(run, note)
        if fresh:
            base = fresh
            code, out = run(["git", "rev-parse", "HEAD"])
            head = out.strip().splitlines()[-1] if code == 0 and out.strip() else head
            code, out = run(["git", "push", "origin", "HEAD:master"])
            if code == 0:
                code, ref = run(["git", "ls-remote", "origin", "refs/heads/master"])
                if code == 0 and ref.split("\t")[0].strip() == head:
                    note("pushed to master (%s), on one retry against the master as it stood" % head[:9])
                    return 0
                note("::error::the retry reported success and master is not this commit "
                     "(master=%r, head=%r)" % (ref.strip().split("\t")[0] if ref.strip() else "", head))
                return 2
            refusal = one_line(out)
            note("master refused the retry too (%s); landing it as a pull request instead" % refusal)
        else:
            note("landing it as a pull request instead, at the base this run measured")
    else:
        note("master refused the push (%s); landing it as a pull request instead" % refusal)

    # The ordinary door: the same files, one branch, one pull request.
    keep = tempfile.mkdtemp(prefix="derive-")
    try:
        for path in saved:
            code, body = run(["git", "show", "%s:%s" % (head, path)])
            if code != 0 or not body.strip():
                note("::error::cannot read %s at %s: %s"
                     % (path, head[:9], body.strip()[:200] or "it came back empty"))
                return 2
            # An artifact read back empty or truncated would be written over a
            # committed one and committed as that. Refuse the shape, not just the
            # return code: a `git show` that answers with nothing is not a file.
            if path.endswith(".json"):
                try:
                    json.loads(body)
                except ValueError as exc:
                    note("::error::%s at %s is not JSON (%s): refusing to write it" % (path, head[:9], exc))
                    return 2
            target = os.path.join(keep, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w", encoding="utf-8") as f:
                f.write(body)

        # One landing at a time on the record's own branch.
        #
        # A cut is a new head on `capy/derive`, and a head is what a gate is for: the pull
        # request's `busty` run is keyed on the ref, so the cut that arrives while the
        # previous gate is still queued *cancels* it. Measured on 18 Dec: #1390's three cuts
        # each evicted the gate before it, so the head a person was asked to merge carried no
        # `selftest` row at all and the merge happened with the required checks pending. Six
        # record pull requests in a row then read as 1 h 29 m to 6 h 54 m of waiting, and it
        # was a race, not six slow merges.
        #
        # So: while master has not moved since the open cut's own tree, this run has nothing
        # the open pull request does not already say — the record is a function of that tree,
        # and every run restamps `host` and `measured_at` — and it publishes nothing, which
        # leaves the gate on that head to finish. When master *has* moved, the open cut
        # describes a tree nobody is on any more, so it is closed first and this run's cut is
        # the only target left. Unreadable state (`gh` absent, a token refused, no JSON)
        # publishes, because a record that cannot be landed is worse than one that is early.
        target = record_target(run, branch)
        if target:
            number, previous = target
            run(["git", "fetch", "--no-tags", "origin", "master"])
            run(["git", "fetch", "--no-tags", "origin", branch])
            base = ""
            code, out = run(["git", "rev-parse", previous + "^"])
            if code == 0 and out.strip():
                base = out.strip().splitlines()[-1]
            code, out = run(["git", "rev-parse", "origin/master"])
            master_now = out.strip().splitlines()[-1] if code == 0 and out.strip() else ""
            if base and master_now and base == master_now:
                note("PR #%s is the record's target and master has not moved since it was cut: "
                     "superseding nothing (%s)" % (number, concluded(run, number)))
                return 0
            if base and master_now:
                run(["gh", "pr", "close", str(number), "--comment",
                     "Superseded: master moved past `%s`, the tree this cut measured, so the next "
                     "cut on `capy/derive` is the record's only target." % base[:9]])
                note("closed PR #%s: master moved past the tree it was cut on (%s -> %s), so this "
                     "run's cut is the only target" % (number, base[:9], master_now[:9]))
            else:
                note("PR #%s is open and its base could not be read: publishing alongside it" % number)

        code, out = run(["git", "fetch", "origin", branch])
        lease = ""
        if code == 0:
            # The branch is based on the tree this run measured, not on its own previous
            # tip, so the push replaces whatever is on it: pin that to the sha it holds
            # right now, because a writer branch another run (or a person) has touched
            # must not lose a commit to this one.
            pinned, listing = run(["git", "ls-remote", "origin", "refs/heads/" + branch])
            if pinned != 0:
                note("::error::cannot read %s on origin to pin the push: %s"
                     % (branch, listing.strip()[:300]))
                return 2
            sha = listing.split("\t")[0].strip() if listing.strip() else ""
            if sha:
                lease = "--force-with-lease=%s:%s" % (branch, sha)
        # On `head`: the commit that carries the five files this run wrote. Basing the
        # branch on its own previous tip instead left a base master had long moved past,
        # and any landing that touched `compiler/corpus/floor.tsv` or the corpus page then
        # made this pull request read CONFLICTING while its numbers were the run's own —
        # a correct measurement nobody can land.
        run(["git", "checkout", "-B", branch, head])
        for path in saved:
            shutil.copyfile(os.path.join(keep, path), os.path.join(root, path))
        # A promoted case is already in this working tree from the measurement; the five
        # are copied from the commit for the same reason they always were.
        code, out = run(["git", "status", "--porcelain", "--"] + files)
        if out.strip():
            run(["git", "add"] + files)
            code, out = run(["git", "commit", "-m", subject])
            if code != 0:
                note("::error::cannot add this run's files to %s: %s" % (branch, out.strip()[:300]))
                return 2
        # `head:refs/heads/<branch>`, not the local ref: the sha this run measured is then
        # in the argument a reviewer reads, and a local branch that drifted cannot stand
        # in for it.
        code, out = run(["git", "push"] + ([lease] if lease else [])
                        + ["origin", "%s:refs/heads/%s" % (head, branch)])
        if code != 0:
            note("::error::cannot push %s: %s" % (branch, out.strip()[:400]))
            return 2
    finally:
        shutil.rmtree(keep, ignore_errors=True)

    code, out = run(["gh", "pr", "list", "--head", branch, "--state", "open",
                     "--json", "number", "--jq", ".[0].number // empty"])
    number = out.strip().splitlines()[-1] if out.strip() else ""
    if code == 0 and number:
        code, out = run(["gh", "pr", "comment", number, "--body",
                         body_of(run_url, head, measured, built=built, verdict=verdict,
                                 promoted=promoted, retired=retired, base=base)])
        if code != 0:
            note("::error::cannot comment on PR #%s: %s" % (number, out.strip()[:300]))
            return 2
        note("updated PR #%s" % number)
        return 0
    code, out = run(["gh", "pr", "create", "--base", "master", "--head", branch,
                     "--title", "chore(derived): re-measure the conformance corpus and raise the floors",
                     "--body", body_of(run_url, head, measured, built=built, verdict=verdict,
                                       promoted=promoted, retired=retired, base=base)])
    if code != 0:
        note("::error::cannot open the derive pull request: " + out.strip()[:400])
        return 2
    # `gh pr create` prints the pull request's URL, and the number is in it: asking
    # GitHub twice for something the first answer already carried is one more call that
    # can fail after the PR exists.
    created = [word for word in out.replace("\n", " ").split() if word.startswith("http")]
    number = ""
    if created:
        number = created[-1].rstrip("/").rsplit("/", 1)[-1]
    if not number:
        code, out = run(["gh", "pr", "view", branch, "--json", "number", "--jq", ".number"])
        number = out.strip() if code == 0 else ""
    note("opened PR #%s %s" % (number or "?", created[-1] if created else ""))
    return 0


def body_of(run_url, head, measured=None, built="artifact", verdict="success", promoted=(), retired=(),
            base=None):
    """What a reader of this pull request is owed about where the numbers came from.

    `built` is `artifact` when the writer measured with a build a `busty` run handed it,
    and `self` when it had to compile the tree because that run never produced one. The
    second case is not a lesser measurement, but it inherits no gate: saying so is the
    difference between a refresh and a certificate. `base` is what the commit was
    re-applied on when master moved between the measurement and the push; it defaults to
    the measured tree, which is the base on the ordinary day.
    """
    where = " (run %s)" % run_url if run_url else ""
    if not measured:
        tree = ""
    elif base and base != measured:
        tree = (" The tree these numbers were measured on is `%s`; master moved while they were "
                "being taken, so the commit was re-applied on `%s`, the master that was there when "
                "the push was refused, and that is the base of this branch." % (measured[:9], base[:9]))
    else:
        tree = (" The tree these numbers were measured on is `%s`, and that commit is the base "
                "of this branch." % measured[:9])
    if built == "self":
        provenance = ("It built `bustc` for this tree itself, because the run that would have "
                      "handed it a build never produced one: the next landing cancelled it. "
                      "**No `selftest` verdict came with this measurement** — the numbers "
                      "describe the tree, they are not a certificate that it passes the gate.")
    elif verdict == "failure":
        provenance = ("The build is that run's artifact, and that run's `selftest` failed — on "
                      "the record this pull request rewrites and on nothing else, which the job "
                      "admitted it for by reading the lane's own record — so **no gate verdict "
                      "came with these numbers**: they describe the tree, and they are what makes "
                      "the record true again, not a certificate that the tree passes.")
    elif verdict == "unrecorded":
        provenance = ("The build is that run's artifact, and that run's `selftest` failed without writing a "
                      "conformance record at all — the lane that writes it never ran, because the step before it "
                      "is red on the floor and the corpus page this pull request rewrites — so the writer admitted "
                      "the tree on the gate it ran itself (`check_derived.py --writer-input`, which tolerates "
                      "exactly those two files), and **no gate verdict came with these numbers**: they describe "
                      "the tree, they are not a certificate that it passes.")
    elif verdict != "success":
        provenance = ("The build is that run's artifact, but its `selftest` never concluded — "
                      "the run was cancelled — so **no gate verdict came with these numbers**: "
                      "they describe the tree, they are not a certificate that it passes.")
    else:
        provenance = ("The build is that run's artifact, the one whose `selftest` passed, so the "
                      "tree these numbers describe is a tree the gate accepted.")
    stale = ""
    if retired:
        stale = (" It also retired %d stale exemption(s) from `conformance/floor.json` -- %s -- because "
                 "this run measured them passing: an exemption that outlives the gap it was written for "
                 "is a hole in the gate, and the case it named is held to `min_passed` from now on."
                 % (len(retired), ", ".join("`%s`" % entry for entry in retired)))
    grew = ""
    if promoted:
        grew = (" It also promoted %d row(s) the compiler outgrew -- %s -- in the same commit "
                "that raised `min_passed` over them: the corpus said the surface was missing and "
                "the run said it was there, byte for byte."
                % (len(promoted), ", ".join("`%s`" % path for path in promoted)))
    return ("The `derive` workflow wrote these five files%s and master refused the push: a "
            "`GITHUB_TOKEN` push cannot satisfy the required checks. The numbers are the run's, "
            "not typed; the commit is `%s`.%s %s\n\n"
            "Merging this is the ordinary landing of a measurement: the same five files "
            "the writer would have pushed.\n\n"
            "**This merge used to be a person's, by design, and is not any more.** The writer "
            "lands nothing by hand -- a `GITHUB_TOKEN` push cannot satisfy master's required "
            "checks -- so the measurement waited here rather than forcing its way in, and "
            "that wait was the largest term in the record's lag: **98.6 minutes median between "
            "this pull request opening and a person merging it**, against a 16.7-minute "
            "measurement, on 30 record pull requests to 19 Dec. So `derive` now merges this "
            "itself, and what keeps that a landing rather than a force is unchanged: only when "
            "GitHub reports `CLEAN` (master's required checks concluded on this head) and only "
            "at `--match-head-commit`, and the five files are the one diff in this repository "
            "that no branch may write, so it cannot conflict with anybody and cannot carry "
            "anyone else's change. A person still reads a measurement whose own `selftest` "
            "reached no verdict, and still reads this one when the merge is refused. **A floor "
            "that must fall** stays a person's for the reason it always was: `--raise-floors` "
            "lowers a rung only by what `compiler/corpus/retirements.tsv` records, so a corpus "
            "that genuinely shrank is a diff somebody writes, not a number this job quietly "
            "moves.%s" % (where, head[:9], tree, provenance, grew + stale))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", default="write.json")
    ap.add_argument("--corpus", default="corpus.json")
    ap.add_argument("--floors", default="floors.json")
    ap.add_argument("--census", default="census.json",
                    help="the report the census raise wrote: whether the trunk's own census artifact "
                         "measured a crate the floor does not name")
    ap.add_argument("--summary", help="a file to append the one line to (the job summary)")
    ap.add_argument("--run-url", default=os.environ.get("DERIVE_RUN_URL"))
    ap.add_argument("--branch", default=BRANCH)
    ap.add_argument("--built", choices=("artifact", "self"), default="artifact",
                    help="how the writer came by the binary it measured with")
    ap.add_argument("--verdict", default="success",
                    help="the triggering run's `selftest` conclusion, or `none` when it never ran")
    args = ap.parse_args(argv)

    notes = []

    def note(line):
        notes.append(line)
        print(line)
        if args.summary:
            with open(args.summary, "a", encoding="utf-8") as f:
                f.write(line + "\n")

    code = publish(shell_runner(), note, branch=args.branch, run_url=args.run_url,
                   moved=groups(args.write, args.corpus, args.floors, args.census),
                   built=args.built, verdict=args.verdict,
                   promoted=said(args.write, "promoted") or [],
                   retired=said(args.write, "retired") or [])
    return code


if __name__ == "__main__":
    sys.exit(main())
