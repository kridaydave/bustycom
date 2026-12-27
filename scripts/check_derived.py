#!/usr/bin/env python3
"""What a pull request may not touch: the files this repository generates.

Fifteen landings in six hours conflicted, nearly every one of them in the same six
files, and none of the six is code: they are the conformance floor, the scoreboard,
the block in the README that renders it, the corpus page, the refusal table and the
exact counts in the corpus test. A branch that added a corpus case wrote to as many
as five of them — the floor's two rungs, the scoreboard's rows, the rendered block,
the refusal table's last line and the test's number — so any two branches landing in
the same hour wrote the same lines of the same files and had to be resolved by hand.

This script is the rule that makes that shape impossible rather than discouraged.
One rule, over everything generated, with one exemption — the publisher, which writes
those files from a measurement of its own and so cannot have generated them by hand:

  a generated file may change in a branch only when the thing that generates it
  changes in the same branch.

The exemption is not a skip, and it is not a privilege of an identity. `--master-push`
judges a push to master by its *content*: none of the five files `scripts/derive_publish.py`
owns — `PUBLISHED` below — is an ordinary landing; a change set inside them must be a
measurement's shape (the record and the block it renders, `MEASURED`, at least), must
hold nothing else, and each of the five on the landing tree must be re-derivable from
its generator — except the scoreboard's own rows, which only a compiler run can
re-derive and which this gate therefore trusts (`published_problems` says the boundary).
Who pushed it is not part of the rule, because a bot's own commit and a
squash merge of the publisher's pull request are the same change and the merge is pushed
by the app that performs it. `--writer` is the publisher's other door, the `capy/derive`
pull request, named by its branch; it buys exactly those five files and refuses anything
else, so a publisher that can carry code is a branch exempting itself by name. Every
other rule, markers included, still runs on both.

So a branch that adds a case changes no generated file at all — the floor is a
minimum, the scoreboard and its block are written by one writer on master, and the
files that exist to be appended to (the refusal table, the corpus page's table) are
`merge=union` in `.gitattributes`, where two branches that each append a row merge
with both rows. A branch that changes a *renderer* may
carry that renderer's output with it, because the output is what the renderer now
produces; nothing else may.

The producers are read out of the files themselves rather than listed here: a
rendered region's marker names the script that renders it
(`<!-- name:key (rendered from A by B) -->`), and a whole-file artifact is listed
with its producer below. A region whose marker names no script is a finding, not a
default: the check cannot tell what may regenerate it.

  ./scripts/check_derived.py --check              # this branch against its merge base
  ./scripts/check_derived.py --check --base HEAD~3
  ./scripts/check_derived.py --simulate           # two concurrent PRs, both merge orders
  ./scripts/check_derived.py --simulate --legacy  # the control: the layout before this change, which
                                                  # is meant to conflict, judged by whether it still does
  ./scripts/check_derived.py --raise-floors       # the writer: raise the corpus floors, never lower one
  ./scripts/check_derived.py --writer-input       # the writer's precondition: the tree it is handed
  ./scripts/check_derived.py --mutate             # every rule proved to fail on its own mutation
  ./scripts/check_derived.py --text               # for humans; JSON is the default

Exit 0 when the change is one a branch may make, 2 when it is not, 4 when the base
cannot be resolved — so a caller can tell "this branch is wrong" from "this clone is
shallow".
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

# Wholly generated artifacts, and the file that writes each one. The list is stated
# rather than discovered — a generated file is a decision, and docs/derived-artifacts.md
# is where the decision is written down — and `--check` fails when an entry stops
# existing, so the list cannot rot into guarding nothing.
DERIVED_FILES = {
    "compiler/slice/phase-stamps.json": ("scripts/compiler_slice.py", None),
    "compiler/slice/phase-stamps-core.json": ("scripts/compiler_slice.py", None),
    "experiments/compat-inventory/results/inventory.json": ("scripts/compat_inventory.py", None),
    "compiler/slice/macro-host-cost.json": ("scripts/macro_host_cost.py", None),
}

# Master-only: no branch writes these, at all. A branch that re-derives them is a
# branch every other open branch now conflicts with — that is the queue's whole
# bottleneck, measured: before this rule, five of the seven open pull requests carried
# three to six of these files each, and two landings in one hour turned four of them
# `CONFLICTING`. The push job on master writes them from its own run's artifact
# (`.github/workflows/busty.yml`), which is also what makes a branch independent of
# master's artifact state: its CI reads master's floor and scoreboard through
# `git show origin/master:`, never its own copies.
MASTER_ONLY = {
    "conformance/scoreboard.json": "scripts/conformance.py --write",
    "conformance/floor.json": "scripts/conformance.py --write",
    "compiler/corpus/floor.tsv": "scripts/check_derived.py --raise-floors",
}

# The four files the layout before this change made every branch rewrite. They are the
# control's own assertion: `--simulate --legacy` rebuilds that layout on purpose and is
# green only while each of these still conflicts in both orders. The caller's check used
# to be a phrase (`grep -q 'conflicted in'`), which passed on any conflict at all — and,
# printed three lines under the real simulation's verdict in the same log, read as a red
# gate on master's tree to two threads that went looking for one.
PRE_CHANGE_SHARED = ("compiler/corpus/Cargo.toml", "compiler/corpus/programs.tsv",
                     "compiler/corpus/refusals.tsv", "conformance/floor.json")

CORPUS_FLOOR = "compiler/corpus/floor.tsv"
RETIRED = "compiler/corpus/retirements.tsv"
PROMOTED = "compiler/corpus/promotions.tsv"
CORPUS = "compiler/corpus"
# The conformance corpus, whose fixtures are the only binary paths a change set may
# carry: a case ships a file for `include_bytes!` to fold, and its bytes are compared.
CORPUS_CONFORMANCE = "conformance/corpus"

# The corpus's cases: the files whose appearance or disappearance a floor is a promise
# about. The ledgers and the floor itself are outside this set on purpose — a tree may
# carry a stale page or floor and still be judged, so the check that reads them keeps a
# condition as narrow as the claim it makes (TBE-367's reviewer found it was not).
CORPUS_CASES = ("compiler/corpus/src/bin/", "compiler/corpus/refusals/", "conformance/corpus/")

# What the floors are counted *from*: the cases above, and the refusal table whose rows
# carrying a rustc code are `min_rustc_rows` (`corpus_counts`). This is the set
# `floor_context` selects the floor arm on, and it is wider than the case set on purpose:
# a change to `compiler/corpus/refusals.tsv` moved a floored count and asked no arm, so a
# branch could drop 40 of 121 coded rows and read `--check` ok at 81 against a floor of
# 120. It stays narrower than the directory, because `floor.tsv` and the corpus page are
# what that arm judges: selecting it on them turned a floor failure into a skip
# (TBE-367's review, finding B).
CORPUS_SOURCES = CORPUS_CASES + ("compiler/corpus/refusals.tsv",)

# What `--writer` may publish: exactly what `scripts/derive_publish.py` commits, named
# the same way and for the same reason. The exemption is the publisher's output and
# nothing else — a change set that holds one line of code beside these five is a
# branch wearing the publisher's name, which is the shape this gate exists to refuse.
# `harness/tests/test_derived.py` holds this set equal to that script's `FILES`.
PUBLISHED = {
    "conformance/scoreboard.json",
    "conformance/floor.json",
    "README.md",
    "compiler/corpus/floor.tsv",
    "compiler/corpus/README.md",
    # The crate census's floor: `compiled` and the crate names behind it. It is a
    # measurement of the compiler -- 22 crates built with `RUSTC` naming bustc -- so no
    # branch can take it, and the writer raises it from the `census` lane's own artifact
    # for the landing (`scripts/crate_census.py --write --as-writer`) rather than building
    # the tree a second time. It travels alone: a raise that had to carry a corpus
    # re-measure would be a raise nobody makes, which is how a floor comes to lag the
    # tree by exactly the last wall that was fixed.
    "distance/floor.json",
}

# What the writer may publish is the five plus the promotions record. The record says why
# a case's expectation moved, and a branch cannot write it without every other branch that
# promoted a row conflicting over the same last line -- `merge=union` does not help, because
# GitHub computes a pull request's mergeability without running a custom merge driver (a
# branch appending to `refusals.tsv`, which is attributed, merges cleanly in git and reads
# CONFLICTING on GitHub). So a branch flips the case's header and says why in its commit,
# and the writer appends the row on master beside the rung it raises.
PUBLISHED_BY_WRITER = PUBLISHED | {PROMOTED}

# The two of those five that a measurement always rewrites together: the record and the
# block rendered from it. `scripts/conformance.py --write` writes both or neither, so a
# landing that carries one of the other three without them is a hand edit, while a
# landing that carries only the scoreboard and its block is a measurement that found the
# floors and the corpus counts where they already were. Measured on the publisher's own
# pull request #246, whose landing moves three of the five — the record, the block and
# the floor — and leaves `compiler/corpus/floor.tsv` and its page untouched.
MEASURED = {"conformance/scoreboard.json", "README.md"}

# The groups a landing's measurement travels in. A push carrying one member of a group
# must carry the whole of it -- the record and the block rendered from it are written
# together -- and each group is a measurement of its own, so a census raise lands without
# a corpus re-measure and a corpus re-measure lands without one.
MEASURED_GROUPS = (MEASURED, {"distance/floor.json"})

# Two of the five are pages, and a page is not generated end to end: it carries prose a
# branch writes (the corpus page says what the corpus tests explain; the README states
# what the instrument does) around one rendered region. Naming the whole file made a
# landing that added a sentence to that prose beside its code a publisher's hand edit —
# #354 was refused on master for exactly that, after its own branch rule allowed it,
# while the rule below judges the other three as generated wholesale.
PAGES = {"README.md", "compiler/corpus/README.md"}

# The regions that have a writer on master: one job re-renders them, so a branch
# never carries one and the gate allows them to move only with their renderer. Every
# other region in the repository is rendered by whoever re-measures its data (the
# compat inventory page, the budget block, the experiment pages), where carrying the
# page beside its artifact is the only way the work can land at all.
WRITER_REGIONS = ("conformance:scoreboard", "corpus:programs")

# A rendered region: `<!-- name:key (rendered from A by B) -->` closes at
# `<!-- /name:key -->`.
REGION = re.compile(r"<!--\s*(/)?([a-z0-9-]+:[a-z0-9-]+)\b([^>]*)-->")
RENDERED_BY = re.compile(r"\bby\s+([\w./-]+\.(?:py|rs|sh|mjs|js))\b")
RENDERED_FROM = re.compile(r"\brendered from\s+([\w./*-]+\.(?:json|tsv|md))\b")

class NoBase(Exception):
    """The base revision this check needs is not in this clone."""


def run(argv, cwd=None, env=None):
    return subprocess.run(argv, cwd=cwd, capture_output=True, text=True, env=env)


def git(*args, cwd=None, check=True):
    result = run(["git"] + list(args), cwd=cwd or ROOT)
    if check and result.returncode != 0:
        raise NoBase("git %s: %s" % (" ".join(args), result.stderr.strip() or result.stdout.strip()))
    return result


def judged_base(asked=None, cwd=None):
    """The revision a pull request's change set is measured from.

    `asked` is a caller's `--base`, and it wins.

    Otherwise a pull request is measured from the base its merge ref was built on.
    GitHub checks out `refs/pull/N/merge`, whose first parent is that base tip
    exactly, while `origin/master` is whatever master the fetch found: in a checkout
    whose fetch is older than the merge ref, `merge-base(origin/master, HEAD)` is that
    older commit, and the diff from it then carries master's own landings as if this
    branch had made them — a branch that adds one corpus case is told it rewrote
    `conformance/scoreboard.json` and `conformance/floor.json`, which master's writer
    landed and this branch has never seen. That is the same mistake as reading a
    master *ahead* of the merge ref, one direction over, and the repair is the same:
    the base fixed in the checkout is the base, so read that.

    A push to master is a single-parent checkout and falls through to `base_of`, where
    its parent — or master itself — is the change it is.
    """
    if asked:
        return asked
    root = cwd or ROOT
    if git("rev-parse", "--verify", "--quiet", "HEAD^2", cwd=root, check=False).returncode != 0:
        return base_of(None, cwd=root)
    first = git("rev-parse", "--verify", "--quiet", "HEAD^1", cwd=root, check=False)
    return first.stdout.strip() if first.returncode == 0 else base_of(None, cwd=root)


def base_of(asked=None, cwd=None):
    """The revision a branch is judged against: its merge base with master.

    The three steps are ordered by what they know, and the last one refuses rather
    than judging a branch against nothing:

    `origin/master` or `master`, when this clone has it. A `pull_request` checkout
    fetches the merge ref and not the base branch's refs, so a clone can hold a
    perfectly good history and no `origin/master` at all — that is the case the
    second step is for.

    A parent commit, when it does not: `HEAD^1` is where the two things this gate
    is asked about actually diverge. On a merge head — the merge ref GitHub builds
    for a pull request — the first parent is the base the head was merged with, so
    `HEAD^1..HEAD` is the pull request's own change set; on an ordinary branch head
    it is that branch's previous commit, which is what a dispatch rehearses. When
    even that is absent the clone is too shallow to hold a change set at all, and
    the caller must fail loudly: a guard that silently judged against nothing would
    pass everything, which is worse than a red.
    """
    if asked:
        return asked
    for candidate in ("origin/master", "master"):
        if git("rev-parse", "--verify", "--quiet", candidate, cwd=cwd, check=False).returncode == 0:
            return candidate
    for candidate in ("HEAD^1", "HEAD~1"):
        if git("rev-parse", "--verify", "--quiet", candidate, cwd=cwd, check=False).returncode == 0:
            return candidate
    raise NoBase("no `origin/master`, no `master`, and no parent commit: this clone cannot say where the branch "
                 "diverged. Name a base with --base, or fetch one")


def regions_of(text):
    """Every rendered region in a document: name -> (first line, last line, body, marker).

    The body is the text between the markers, which is the unit the rule compares:
    it does not care that lines above it moved, only that what it renders changed.
    """
    out = {}
    opened = {}
    lines = text.splitlines()
    for number, line in enumerate(lines, start=1):
        for match in REGION.finditer(line):
            closing, name, rest = match.group(1), match.group(2), match.group(3) or ""
            if closing:
                if name in opened:
                    at, marker = opened.pop(name)
                    out[name] = (at, number, "\n".join(lines[at:number - 1]), marker)
            else:
                opened.setdefault(name, (number, rest))
    return out


def producer_of(marker):
    """The script a region's marker names as its renderer, and the artifact it reads."""
    by = RENDERED_BY.search(marker)
    frm = RENDERED_FROM.search(marker)
    return (by.group(1) if by else None), (frm.group(1) if frm else None)


def ratchet_values(path, text):
    """The rungs a floor states, as a dict, or {} when it states none.

    Read by the writer, which raises a floor from a count it took; a branch no longer
    reaches this, because a floor is master-only and a branch that moves one fails
    before any rung is read.
    """
    if text is None:
        return {}
    if path.endswith(".json"):
        try:
            document = json.loads(text)
        except ValueError:
            return {}
        if not isinstance(document, dict):
            return {}
        keys = tuple(document)
        return {key: document[key] for key in keys if isinstance(document.get(key), int)}
    values = {}
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        key, _, value = line.partition("\t")
        try:
            values[key.strip()] = int(value.strip())
        except ValueError:
            continue
    return values


def produced_here(changes, allowed):
    """Whether this change set holds the generator a generated file names.

    A marker may name its renderer by a path relative to its own directory
    (`derive.py` beside the experiment), so a path that ends in the named one
    counts: the rule is that the generator moved in this branch, not that the
    marker spelled the whole path.
    """
    for name in allowed:
        if not name:
            continue
        for path in changes:
            if path == name or path.endswith("/" + name) or name.endswith("/" + path):
                return True
    return False


def moved_regions(change):
    """The rendered regions of one page that this change set moved, in name order.

    The unit the whole rule is about: a block is generated, the sentences around it are
    written. A region that appeared or disappeared moved too — removing a rendering by
    removing its marker is a change to the page either way.
    """
    before = regions_of((change or {}).get("base_text") or "")
    after = regions_of((change or {}).get("head_text") or "")
    names = [name for name in after if name not in before or before[name][2] != after[name][2]]
    names.extend(name for name in before if name not in after)
    return sorted(names)


def promoted_cases(changes):
    """The corpus cases this change set's added `promotions.tsv` rows name.

    A promotion is one act in two halves: the writer rewrites the case's header from
    the `refuse` row it was to the `pass` row rustc now produces, and appends the row
    that says why. So the case file is the writer's own output — it is what the
    measurement wrote — and the only path outside the publisher's five that a
    measurement may carry. `judged` reads the allow-list out of the record rather than
    taking it from a caller, so a case that moved with no row naming it is still the
    hand edit the gate exists to refuse.
    """
    entry = changes.get(PROMOTED) or {}
    head = entry.get("head_text")
    if not head:
        return set()

    def rows(text):
        return {line.split("\t")[0].strip() for line in (text or "").splitlines()
                if line.strip() and not line.strip().startswith("#")}

    return rows(head) - rows(entry.get("base_text"))


def settled_pages(changes, root=ROOT):
    """Pages in a measured group that already render what this change set's record holds.

    A re-measurement moves rows without moving a total: the block the record renders is
    byte-identical, so the writer commits the record alone (#1832) and the group read as
    half a measurement. The page is still the record's own output — unchanged is not
    hand-written. A page whose region is not the render is not settled, so the "page
    alone" and "block edited by hand" refusals stand.
    """
    record = (changes.get("conformance/scoreboard.json") or {}).get("head_text")
    if not record:
        return set()
    conformance = _script("conformance")
    if conformance is None:
        return set()
    try:
        expected = conformance.render(json.loads(record))
    except Exception:
        return set()
    settled = set()
    for path in PAGES:
        try:
            with open(os.path.join(root, path), encoding="utf-8") as f:
                page = f.read()
            start, end = conformance.block_of(page)
        except Exception:
            continue
        if page[start:end].strip() == expected.strip():
            settled.add(path)
    return settled


def judged(changes, publisher=False, master_push=False, settled=()):
    """The violations in one change set. Pure, so `--mutate` can feed it fictions.

    `changes` maps a path to `{"base_text": str|None, "head_text": str|None}`. A
    path is a violation when it is generated and the thing that generates it is not
    in the same change set, or when it raises a ratchet.

    `publisher` relaxes the rule for `PUBLISHED` alone: those five files are the
    publisher's own output, so nothing generated them by hand. Every other path in
    the set is a violation, generated or not — the writer publishes its five files
    and may not touch anything else. It is granted to the `capy/derive` pull request
    by its branch name, and to nothing else: a branch writes its own commit titles.

    The one path outside the five a measurement may carry is the corpus case it
    promoted, and the allow-list is read out of the record rather than asked for:
    `promoted_cases` names the cases this change set's added `promotions.tsv` rows
    name, so the case and the row that says why it moved travel together and a case
    with no row is still refused.

    `master_push` is a push to master, and it is judged by its *content*, never by who
    pushed it. A push touching none of the five is an ordinary landing and meets every
    rule below unchanged. A push touching any of them must touch **exactly all five** —
    a bot's own commit and a squash merge of the publisher's pull request are the same
    change, and neither carries an identity the rule needs — and then `published_problems`
    asks whether each of the five is what its generator produces. One of the five, or
    five plus a line of code, is the hand-written artifact this gate exists to refuse.

    The two pages are counted where a *rendered region* in them moved (`PAGES`,
    `moved_regions`): a landing that adds a sentence to the corpus page's prose beside its
    code is a branch's ordinary work, which its own branch rule allows, and naming the
    whole file refused it on master (#354). A hunk inside a region is the opposite case
    and is named by region, because that block is the publisher's output.

    A page whose region did not move is still carried when it already renders what the
    record in this change set holds (`settled_pages`): a re-measurement that moves a row
    and no total commits the record alone, and refusing it made a legitimate landing red
    on master (#1832).
    """
    problems = []
    if master_push:
        # The three wholly generated files, and the two pages whose region moved. A page
        # the push only wrote prose in is not the publisher's file: nothing regenerates a
        # sentence, and the branch rule says the same (a region moves only with its
        # renderer).
        regions = {path: moved_regions(changes[path]) for path in PAGES if path in changes}
        touched = sorted(path for path in changes
                         if path in PUBLISHED_BY_WRITER and (path not in PAGES or regions[path]))
        if touched:
            promoted = promoted_cases(changes)
            extra = sorted(path for path in changes
                           if path not in PUBLISHED_BY_WRITER and path not in promoted)
            # A landing must carry at least one *complete* measurement and no half of
            # another: the record and the block rendered from it are written together,
            # the census floor is a measurement of its own, and a path outside every
            # group is only a measurement when the record's group is there — which is
            # what makes "the corpus floor alone" a hand edit and not a raise.
            carried_groups = [group for group in MEASURED_GROUPS if group <= (set(touched) | set(settled))]
            partial = {path for group in MEASURED_GROUPS
                       if (set(touched) | set(settled)) & group and not group <= (set(touched) | set(settled))
                       for path in group - (set(touched) | set(settled))}
            missing = sorted(partial | (set() if carried_groups else MEASURED))
            if extra:
                hand_edit = ""
                if any(regions.values()):
                    hand_edit = ("; %s moved a rendered region (%s), and a region is what its renderer writes"
                                 % (", ".join(path for path in sorted(regions) if regions[path]),
                                    ", ".join("`%s`" % name for path in sorted(regions) for name in regions[path])))
                problems.append(
                    "this push touches %d of the publisher's files and also %d other path(s) (%s)%s. Those files "
                    "are written by scripts/derive_publish.py from its own measurement; a landing that carries a "
                    "line of code beside them is the hand-edited artifact this gate exists to refuse"
                    % (len(touched), len(extra), ", ".join(extra[:6]), hand_edit))
            elif missing:
                problems.append(
                    "this push touches %d of the publisher's files (%s) and not %s. A measurement rewrites "
                    "the record and the block it renders every time it moves, so a landing that carries one of "
                    "these files by hand — the floor alone, the page alone — is not a measurement"
                    % (len(touched), ", ".join(touched), " or ".join(missing)))
            return problems
    for path in sorted(changes):
        if publisher:
            if path in PUBLISHED_BY_WRITER or path in promoted_cases(changes):
                continue
            problems.append("%s: the writer may publish only its own files (%s), and this one is not among "
                            "them. `--writer` is the publisher's exemption, not a branch's licence to skip the "
                            "gate" % (path, ", ".join(sorted(PUBLISHED))))
            continue
        if path == PROMOTED:
            problems.append("%s is the writer's record: a branch promotes a case by flipping its header "
                            "(`kind = \"pass\"`, `stdout` and `exit` from rustc, no `code`) and the writer appends "
                            "the row on master in the same commit that raises `min_passed`. A branch that edits this "
                            "table is a table every other open branch conflicts over, and `merge=union` does not "
                            "save it: GitHub computes mergeability without running custom merge drivers" % PROMOTED)
            continue
        if path in MASTER_ONLY:
            # The floor's writer is a script in this tree, so a branch that changes that
            # script may carry the rung it derives — the documented "a generated file moves
            # with its generator" case, and the only shape in which a branch is allowed to
            # move this file. It is not a licence for a number: `published_problems` then
            # asks whether every carried rung is the one `--raise-floors` derives for this
            # tree, so a hand-written value is refused where a derived one is not.
            #
            # The other two are measurements (`scripts/conformance.py --write`,
            # `scripts/derive_publish.py`) whose artifact is a compiler run no branch makes,
            # and the scoreboard and its two floors stay refused here for that reason.
            if path == CORPUS_FLOOR and MASTER_ONLY[path].split()[0] in changes:
                continue
            problems.append("%s is written on master, by %s from its own run's artifact: a branch that changes it "
                            "is a branch every other open branch conflicts with, and its numbers are a measurement "
                            "this branch did not take. Change the corpus; the push job re-derives it after the "
                            "landing" % (path, MASTER_ONLY[path]))
            continue
        if path in DERIVED_FILES:
            producer, source = DERIVED_FILES[path]
            allowed = [producer, source]
            if not produced_here(changes, allowed):
                problems.append("%s is generated by %s: a branch may carry it only when it changes %s, and this "
                                "one does not. Change the input; the writer re-measures and commits the output on "
                                "master" % (path, producer, " or ".join(name for name in allowed if name)))
            continue
        if not path.endswith((".md", ".markdown")):
            # A rendered region is a block of a *page*. A source file that holds a
            # marker as a string literal — this check's own tests do — is not one.
            continue
        base_text = changes[path].get("base_text")
        head = changes[path].get("head_text")
        before = regions_of(base_text) if base_text else {}
        after = regions_of(head) if head else {}
        if not before and not after:
            continue
        for name, (first, last, body, marker) in after.items():
            producer, source = producer_of(marker)
            if producer is None:
                problems.append("%s line %d-%d renders `%s` and its marker names no script: nothing says what may "
                                "regenerate it, so this check cannot tell an edit from a rendering"
                                % (path, first, last, name))
                continue
            moved = name not in before or before[name][2] != body
            if not moved:
                continue
            # A region with a writer on master may move with its *renderer* and never
            # with its data: the renderer changing means the block must be carried or
            # it no longer matches what the tree produces, while the data changing is
            # the writer's to render, and a branch that renders it instead is the copy
            # two branches then conflict over — in the worst file of the census. A
            # region with no writer is the branch's to carry beside its artifact,
            # because nothing else will.
            writer_owned = name in WRITER_REGIONS
            allowed = [producer] if writer_owned else [producer, source]
            if not produced_here(changes, allowed):
                problems.append("%s line %d-%d is the rendered `%s` region, written by %s: a branch may carry it "
                                "only when it changes %s, and this one does not. Edit the artifact it reads, or "
                                "let the writer re-render" % (path, first, last, name, producer,
                                                             " or ".join(n for n in allowed if n)))
        for name, (first, last, body, marker) in before.items():
            if name not in after:
                producer, _source = producer_of(marker)
                problems.append("%s's rendered `%s` region (line %d-%d, written by %s) is gone: a branch removes a "
                                "rendering by removing its generator, not its output"
                                % (path, name, first, last, producer or "an unnamed script"))
    return problems


def _script(name):
    """One of this directory's scripts, loaded by path, so `--check` pays for it only
    when a publisher landing actually has to be re-derived.

    Nothing is written for it: a bytecode cache in `scripts/__pycache__` is a file this
    gate would have put in the tree it is judging. Reading the tree and rendering in
    memory is the whole of what a re-derivation is allowed to do.
    """
    import importlib.util
    import sys
    path = os.path.join(HERE, name + ".py")
    spec = importlib.util.spec_from_file_location("_derived_" + name, path)
    if spec is None or spec.loader is None:
        return None
    module = importlib.util.module_from_spec(spec)
    was = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    try:
        spec.loader.exec_module(module)
    except Exception:
        return None
    finally:
        sys.dont_write_bytecode = was
    return module


def _json_at(root, path, problems):
    try:
        with open(os.path.join(root, path), encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        problems.append("%s cannot be read as JSON, so nothing can re-derive it: %s" % (path, e))
        return None


def _region_problem(root, path, expected, block_of, label):
    """A rendered page against the artifact it renders, character for character."""
    try:
        with open(os.path.join(root, path), encoding="utf-8") as f:
            page = f.read()
    except OSError as e:
        return "%s cannot be read, so its `%s` region cannot be checked: %s" % (path, label, e)
    try:
        start, end = block_of(page)
    except Exception as e:
        return "%s has no readable `%s` region: %s" % (path, label, e)
    if page[start:end].strip() != expected.strip():
        return ("%s's `%s` region is not what its renderer produces from the artifact beside it: the page was "
                "edited by hand or the artifact moved without it" % (path, label))
    return None


def carries_the_floor(changes):
    """Whether this change set moves the corpus floor beside the script that derives it.

    The one shape a branch may carry `compiler/corpus/floor.tsv` in: `judged` allows the
    file only when the floor's own writer moves with it, and both the arm that reads the
    counts and the check that the carried rung is the derived one ask this same question,
    so `floor_context` and `published_problems` cannot answer it differently.
    """
    if not changes:
        return False
    return CORPUS_FLOOR in changes and MASTER_ONLY[CORPUS_FLOOR].split()[0] in changes


def floor_context(changes, master_push=False):
    """Which arm of the floor comparison a change set needs, if any.

    A landing that carries the publisher's five is the one context where the floor must
    cover the corpus it measured; a change set that touches anything a floored count is
    taken from (`CORPUS_SOURCES`: a case, or the refusal table's coded rows) is a tree
    that has to be asked whether the corpus still holds what the floor promised. Anything
    else needs no arm: no counted file moved, so no count can have.

    Written as its own function because the arm this returns is the whole point of
    TBE-367, and a rule whose only caller is a test is a rule with no caller at all —
    the reviewer of #268 measured a corpus one program under its floor and every gate
    on that tree said ok.
    """
    if master_push and changes and set(changes) <= PUBLISHED:
        return "publisher"
    if any(str(path).startswith(CORPUS_SOURCES) for path in changes):
        return "branch"
    # A branch carrying the floor beside its own writer is asking a question about the
    # floor: its rungs have to be the ones this tree derives. That is the one change set
    # that moves a floored file without moving a counted one, and before this arm it asked
    # nothing (the counts were never read for it).
    if carries_the_floor(changes):
        return "branch"
    return None


def landed_retirements(root=ROOT):
    """How many retirements the record and the tree agree have actually happened.

    A row that is still present, or a replacement that is missing, is not a landed
    retirement — it is a record the gate refuses, and it buys no lowering.
    """
    counted = 0
    for entry in retirement_rows(root):
        if not entry["case"] or not entry["replaced_by"]:
            continue
        if not os.path.exists(os.path.join(root, entry["case"])) and \
                os.path.exists(os.path.join(root, entry["replaced_by"])):
            counted += 1
    return counted


def retirement_rows(root=ROOT):
    """The `retired` record: `compiler/corpus/retirements.tsv`, one trade per line.

    Each line is `case<TAB>replaced_by`, naming a refusal row and the program that
    answers the same question. The record is an *input* and not a derived file, because
    the pull request that retires a row is the one that has to write it — and a branch
    may not write anything generated.

    It is what makes a falling `min_refusals` a derived value rather than a hand edit:
    without it a retirement is a shrink, the branch rule refuses it, and the only way to
    land one is to skip a gate.
    """
    path = os.path.join(root, RETIRED)
    entries = []
    try:
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        return entries
    for line in lines:
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        case, _, replacement = stripped.partition("\t")
        entries.append({"case": case.strip(), "replaced_by": replacement.strip()})
    return entries


def promotion_rows(root=ROOT):
    """`compiler/corpus/promotions.tsv`: the cases the compiler grew into.

    One `case<TAB>now_passes` line each. A promotion is not a retirement and it explains
    no floor: the refused tally is floored by nothing (`conformance.py` says so in as many
    words), and a compiler-corpus row that becomes a program is a `retired` entry with its
    replacement. What the record buys is the sentence in a diff that says why a case's
    expectation moved, and the gate's answer is whether that sentence is still true.
    """
    path = os.path.join(root, PROMOTED)
    cases = []
    try:
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        return cases
    for line in lines:
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        case, _, verdict = stripped.partition("\t")
        cases.append((case.strip(), verdict.strip()))
    return cases


def promotions(root=ROOT):
    """Whether each promoted case still says what the record claims it says."""
    problems = []
    for case, verdict in promotion_rows(root):
        if not case:
            problems.append("%s holds a line with no case in it" % PROMOTED)
            continue
        if verdict != "now_passes":
            problems.append("%s names %s with %r: a promotion records `now_passes`, and anything else is a "
                            "claim this gate cannot read" % (PROMOTED, case, verdict))
            continue
        path = os.path.join(root, case)
        if not os.path.exists(path):
            problems.append("%s records %s as promoted and this tree does not hold it: a promotion is a case "
                            "that stayed, so a missing one is a deleted one" % (PROMOTED, case))
            continue
        header = []
        try:
            with open(path, encoding="utf-8") as f:
                for line in f:
                    if line.strip() == "// ---":
                        break
                    header.append(line)
        except OSError as e:
            problems.append("%s cannot be read: %s" % (case, e))
            continue
        kinds = [line.split("=", 1)[1].strip().strip('"') for line in header
                 if line.strip().startswith("// kind") and "=" in line]
        if kinds and kinds[0] != "pass":
            problems.append("%s is recorded as promoted and its header still says `kind = %s`: the record and "
                            "the case disagree, and the case is the one that runs" % (case, kinds[0]))
    return problems


def retirements(root=ROOT, changes=None):
    """What the record claims, and how much of it a branch may spend.

    Returns `(spendable, problems)`. Two kinds of truth, kept apart on purpose:

    - **the tree's**, which holds in every context — the retired row is gone (a
      retirement is a deletion, so a row that came back means the record is stale) and
      the replacement program is there (a retirement with no replacement is a shrink
      wearing the word, and a floor lowered for it would be a floor over a corpus that
      lost a question);
    - **this change set's**, which is what a branch may spend — only an entry the change
      set introduces can buy a branch the right to sit under master's floor, so a branch
      cannot inherit an old retirement and spend it on a shrink of its own.
    """
    problems = []
    entries = retirement_rows(root)
    # A change set that does not carry the record introduces no entry, so it may spend
    # none: master's own entries are already in the floor it published, and counting them
    # again let a branch delete a row with no record of its own and sit under that floor by
    # however many retirements master had ever landed. `changes is None` is a caller
    # judging the tree alone, which is the same nothing-to-spend.
    spendable = 0
    spent_already = set()
    recorded_here = bool(changes) and RETIRED in changes
    if recorded_here:
        base_text = (changes[RETIRED] or {}).get("base_text") or ""
        for line in base_text.splitlines():
            stripped = line.strip()
            if stripped and not stripped.startswith("#") and "\t" in stripped:
                spent_already.add(stripped.partition("\t")[0].strip())
    for entry in entries:
        case, replacement = entry["case"], entry["replaced_by"]
        if not case or not replacement:
            problems.append("%s names %r, and every line must name both the case it retires and the program that "
                            "replaced it, separated by a tab" % (RETIRED, case or replacement))
            continue
        if os.path.exists(os.path.join(root, case)):
            problems.append("%s is recorded as retired in %s and this tree still holds it: either the case came "
                            "back or the record is stale, and a floor lowered for it would be lower than the corpus "
                            "needs" % (case, RETIRED))
            continue
        if not os.path.exists(os.path.join(root, replacement)):
            problems.append("%s retires %s with no replacement program at %s: that is a shrink recorded as a "
                            "retirement, and a floor lowered for it would be a floor over a corpus that lost a "
                            "question. Restore the case, or name the program that answers it"
                            % (case, case, replacement))
            continue
        if recorded_here and case not in spent_already:
            spendable += 1
    return spendable, problems


def published_problems(root=ROOT, publisher=False, floor_only=False, changes=None, writer_input=False):
    """Whether each of the publisher's five files is what its generator produces.

    `judged` answers shape: which of the five a push carries. This answers content, and
    every check here is a pure function of the tree, so none of them needs a compiler:
    the corpus floors are counted from the corpus directory, the scoreboard's totals are
    the sum of its own rows, the conformance floor's rungs sit inside the record it ships
    beside, and both rendered pages are re-rendered from the artifacts they render.

    **Two contexts, and the floor is compared in the one that is asking** (`publisher`):
    on a branch the guarantee is anti-shrink — the corpus still holds at least what
    master's floor promised, so a branch that *adds* programs passes and one that
    removes them fails; in the publisher's context, which is a landing on master, the
    floor must have caught up to the measurement it ships with.

    **The writer's input is a third question** (`writer_input`), and it is the question a
    tree that has only grown its corpus can answer. A landing may not carry the floor
    (it is master-only), so the first tree master holds after one is a corpus over its
    floor and a page behind its corpus — the two things `--raise-floors` and
    `scripts/compiler_corpus.py --write` exist to write. Asking that tree for the
    publisher's five was circular: the assertion was false exactly when the writer had
    not run yet, and a red `selftest` is what kept the writer from running (it needs one
    green). So in this context the two directions of the floor split: a rung under its
    corpus, or a key the corpus holds and the table does not state, is the writer's
    input and is left to it — `--raise-floors` derives both from the directory. A rung
    *above* its corpus is not: it falls only where the retired record accounts for the
    fall (`landed_retirements`), and that is the same rule here as in any other context —
    a corpus that honestly shrank with nothing to record it stays a diff a person makes,
    and it is a finding even on the tree the writer is handed. The corpus page is the
    writer's first step and is likewise skipped; the scoreboard, its block and the
    conformance floor are not, because nothing this writer runs rewrites them from a
    corpus count.

    **The boundary, stated rather than implied:** the scoreboard's rows themselves are
    trusted. Re-deriving a row means compiling its case twice, with `rustc` and with
    `bustc`, and running both — a compiler run this gate does not make and must not make,
    because a gate that measures is a gate that can only run where the toolchain is. So a
    landing that flips one row's verdict and keeps the totals, the block and the rungs
    consistent is not caught here. What the rows answer is the reviewer's question, and
    what remains is exactly what an identity check never gave: the other four files must
    be what their generators produce, and nothing may ride along with them.
    """
    problems = []
    counts = corpus_counts(root)
    spendable, retired_problems = retirements(root, changes)
    problems.extend(retired_problems)
    problems.extend(promotions(root))
    values, floor_rows = {}, []
    try:
        with open(os.path.join(root, CORPUS_FLOOR), encoding="utf-8") as f:
            floor_rows = f.read().splitlines()
    except OSError as e:
        problems.append("%s cannot be read, so nothing says the floors match the corpus: %s" % (CORPUS_FLOOR, e))
    for line in floor_rows:
        stripped = line.strip()
        if not stripped or stripped.startswith("#") or "\t" not in stripped:
            continue
        key, _, value = stripped.partition("\t")
        try:
            values[key.strip()] = int(value.strip())
        except ValueError:
            problems.append("%s states `%s` as %r, which is not a count" % (CORPUS_FLOOR, key.strip(), value.strip()))
    # Which way the floor and the corpus are compared depends on who is asking, and
    # getting that wrong once made the gate refuse the behaviour it exists to reward:
    # a branch that ADDS corpus programs cannot raise `floor.tsv`, because that file is
    # master's to write, so asking it for `floor >= count` failed a branch for growing
    # the corpus (TBE-367). The anti-shrink guarantee on a branch is the other
    # direction — the corpus still holds at least what master's floor promised — and
    # the publisher is the one context where the floor must catch up to what it measured.
    #
    # Except on the tree the writer is handed, where the question is not "is this true"
    # but "does the writer's own step make it true": `raised_floor` is the rung
    # `--raise-floors` writes, so a tree whose every rung is already what that function
    # derives is this job's input, and a tree whose rung it would *not* reach — a fall the
    # retired record does not account for — is a finding here too.
    #
    # A fall is accounted for the same way in the branch context: a branch may spend only
    # the retirement entries its own change set introduces.
    carried = carries_the_floor(changes)
    for key, count in sorted(counts.items()):
        retired = landed_retirements(root) if key == "min_refusals" else 0
        if writer_input or carried:
            derived = raised_floor(values[key], count, retired) if key in values else count
            if derived != count:
                if carried and not writer_input:
                    problems.append("%s states `%s` %d and this tree holds %d: a rung carried by a branch has to be "
                                    "the one --raise-floors derives for the tree it lands on, and that is %d — the "
                                    "licence to carry this file is for the file, never for a number"
                                    % (CORPUS_FLOOR, key, values[key], count, derived))
                else:
                    problems.append("%s states `%s` %d and this tree holds %d: --raise-floors derives %d for it, so "
                                    "this is a fall the record does not account for — the writer raises a rung and "
                                    "lowers one only by what `%s` records"
                                    % (CORPUS_FLOOR, key, values[key], count, derived, RETIRED))
            continue
        if key not in values:
            problems.append("%s does not state `%s`, so a corpus holding %d can shrink past it"
                            % (CORPUS_FLOOR, key, count))
        elif publisher and values[key] > count:
            # The other direction, and the one that reds the fleet: a rung above the count
            # is a trunk that fails its own corpus test (`every_refusal_carries_its_code_
            # and_names_what_it_met` asserts `rows >= min_refusals`), and a landing that
            # carries one was measured on a tree other than the one it lands on. #1223
            # raised `min_refusals` to 268 from a `capy/derive` fork that held 268 while
            # the trunk had retired a row, and every compiler lane was red until the rung
            # was corrected. The writer's `raised_floor` can heal such a rung from the
            # retirement record; this arm is what keeps a *landing* from writing one.
            problems.append("%s states `%s` %d and the tree this landing lands on holds %d: a rung above the "
                            "count is a trunk that cannot pass its own corpus, so this measurement was taken on a "
                            "tree that held more than this one — re-measure it here, and let --raise-floors write "
                            "the rung it derives" % (CORPUS_FLOOR, key, values[key], count))
        elif publisher and values[key] < count:
            problems.append("%s states `%s` %d and the corpus holds %d: that is not what --raise-floors derives "
                            "from the tree this landing measured" % (CORPUS_FLOOR, key, values[key], count))
        elif not publisher and count < values[key] - (spendable if key == "min_refusals" else 0):
            granted = ""
            if spendable and key == "min_refusals":
                granted = " after the %d retirement(s) this change set records" % spendable
            problems.append("%s states `%s` %d and this tree holds %d%s: the corpus shrank below the floor, and a "
                            "floor only rises — a branch that adds programs cannot raise it, and one that removes "
                            "them cannot pass it" % (CORPUS_FLOOR, key, values[key], count, granted))
    if floor_only:
        return problems

    scoreboard = _json_at(root, "conformance/scoreboard.json", problems)
    floor = _json_at(root, "conformance/floor.json", problems)
    if scoreboard is not None:
        rows = scoreboard.get("cases") or []
        totals = scoreboard.get("totals") or {}
        counted = {"cases": len(rows),
                   "passed": sum(1 for row in rows if row.get("verdict") == "passed"),
                   "refused": sum(1 for row in rows if row.get("verdict") == "refused"),
                   "failed": sum(1 for row in rows if row.get("verdict") == "failed")}
        for key, count in sorted(counted.items()):
            if totals.get(key) != count:
                problems.append("conformance/scoreboard.json's totals say %s is %r and its own rows hold %d: the "
                                "record is not the sum of its rows" % (key, totals.get(key), count))
        conformance = _script("conformance")
        if conformance is None:
            problems.append("scripts/conformance.py cannot be loaded, so README.md's block cannot be re-derived")
        else:
            try:
                expected = conformance.render(scoreboard)
            except Exception as e:
                expected = None
                problems.append("scripts/conformance.py cannot render README.md's block from "
                                "conformance/scoreboard.json as it stands (%s: %s), so the page is not "
                                "re-derivable from the record beside it" % (type(e).__name__, e))
            if expected is not None:
                problem = _region_problem(root, "README.md", expected, conformance.block_of,
                                          "conformance:scoreboard")
                if problem:
                    problems.append(problem)
    if floor is not None and scoreboard is not None:
        totals = scoreboard.get("totals") or {}
        for key, other in (("min_cases", "cases"), ("min_passed", "passed")):
            if isinstance(floor.get(key), int) and isinstance(totals.get(other), int) and floor[key] > totals[other]:
                problems.append("conformance/floor.json's `%s` is %d and the record it ships with holds %s %d: a "
                                "floor above its own record fails every branch"
                                % (key, floor[key], other, totals[other]))
    # The corpus page is the writer's first step, not this gate's finding: the derive workflow
    # runs `scripts/compiler_corpus.py --write`, which renders this table from the corpus
    # it reads, so on the tree the writer is handed the table is one landing behind by
    # construction — its staleness is the reason the writer runs.
    if not writer_input:
        corpus = _script("compiler_corpus")
        if corpus is None:
            problems.append("scripts/compiler_corpus.py cannot be loaded, so the corpus page cannot be re-derived")
        else:
            try:
                expected = corpus.render()
            except Exception as e:
                expected = None
                problems.append("scripts/compiler_corpus.py cannot render its table from this tree: %s" % e)
            if expected is not None:
                problem = _region_problem(root, "compiler/corpus/README.md", expected, corpus.block_of,
                                          "corpus:programs")
                if problem:
                    problems.append(problem)
    return problems


def read_bytes(cwd, path):
    try:
        with open(os.path.join(cwd or ROOT, path), "rb") as f:
            return f.read()
    except OSError:
        return None


def read(cwd, path):
    """One path's text, decoded as UTF-8 with replacement, or None when it is not there.

    Replacement rather than strictness because the change set holds whatever the tree
    holds: `git ls-files --others` lists a stray artifact -- a `.records.tmp` a
    measurement left in `compiler/`, a `busty_out.objN` beside a corpus case -- as
    readily as an added source file, and one of those is not text. Dying on it made
    this gate read as broken when the tree was merely dirty; `not_text_problems` names
    the path instead.
    """
    raw = read_bytes(cwd, path)
    return None if raw is None else raw.decode("utf-8", errors="replace")


def decodes(raw):
    """Whether these bytes are UTF-8 text at all."""
    try:
        raw.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True


def base_text(cwd, base, path):
    """`git show <base>:<path>` decoded with replacement, or None when it is not there.

    The base side of a changed path can be binary too -- a branch that deletes an
    artifact has its previous bytes here -- and `git show` through a strict decode
    would raise where the honest answer is 'not text'.
    """
    result = subprocess.run(["git", "show", "%s:%s" % (base, path)], cwd=cwd or ROOT,
                            capture_output=True)
    if result.returncode != 0:
        return None
    return result.stdout.decode("utf-8", errors="replace")


def change_set(base, cwd=None):
    """Every path this branch changed, with the text it changed from and to."""
    out = {}
    result = git("diff", "--name-status", "--no-renames", base, "--", cwd=cwd)
    for line in result.stdout.splitlines():
        fields = line.split("\t")
        if len(fields) < 2:
            continue
        path = fields[-1]
        out[path] = {"base_text": base_text(cwd, base, path),
                     "head_text": read(cwd, path)}
        raw = read_bytes(cwd, path)
        if raw is not None and not decodes(raw):
            out[path]["not_text"] = True
    # A file this branch added is part of its change set before anybody stages it:
    # `git diff` says nothing about an untracked path, so an added program table would
    # not license the region it renders.
    untracked = git("ls-files", "--others", "--exclude-standard", cwd=cwd, check=False).stdout.splitlines()
    for path in untracked:
        if path and path not in out:
            out[path] = {"base_text": None, "head_text": read(cwd, path)}
            raw = read_bytes(cwd, path)
            if raw is not None and not decodes(raw):
                out[path]["not_text"] = True
    return out


def corpus_fixture_paths(root=None):
    """The corpus's fixtures, as paths relative to the corpus directory.

    Fail-closed: a tree whose corpus does not load licenses nothing, so a binary in
    the change set is still named and the reason is the corpus, not the rule.
    """
    module = _script("conformance")
    if module is None:
        return set()
    try:
        return module.corpus_fixtures(os.path.join(root or ROOT, CORPUS_CONFORMANCE))
    except Exception:
        return set()


def not_text_problems(changes, root=None, fixtures=None):
    """Every changed path that is not UTF-8 text, named as the file it is.

    A change set is judged by what its paths contain, and a path with no text in it
    cannot be compared with a generated file: comparing replacement characters would
    report the artifact as edited when the truth is that something binary is sitting
    in the tree. Naming it is the finding -- an untracked temporary is the tree's
    problem and the gate says so, instead of raising `UnicodeDecodeError` and reading
    as though the gate itself were broken.

    One binary path is not a finding: a corpus fixture, which is a file a case names
    in `include_bytes!`/`include_str!` and whose bytes are the thing the corpus
    compares. `scripts/conformance.py` is the authority on which paths those are --
    the same loader `--gate` runs -- so the set cannot drift from the corpus that
    claims it, and a binary the loader does not collect is still named here.
    `fixtures` is the set written as a path relative to the corpus directory; the
    self-test passes it in so the rule can be judged without a tree.
    """
    if fixtures is None:
        fixtures = corpus_fixture_paths(root)
    prefix = CORPUS_CONFORMANCE + "/"
    problems = []
    for path, change in sorted(changes.items()):
        if not change.get("not_text"):
            continue
        if path.startswith(prefix) and path[len(prefix):] in fixtures:
            continue
        problems.append("%s is in the change set and is not UTF-8 text; it cannot be compared with a "
                        "generated file, so remove it or keep it out of the change set" % path)
    return problems


def tree_hygiene(root=ROOT):
    """The findings that belong to the tree rather than to a change set.

    A marker a merge left behind is the same class arriving by hand: it is not code, it
    is a resolution nobody finished, and it reads as prose in a table. A listed artifact
    that no longer exists is a stale entry, and a stale entry is a file that is quietly
    no longer checked. Both hold of any tree, so every context reads them.
    """
    problems = ["%s:%d carries a merge marker: %s" % (row["path"], row["line"], row["text"])
                for row in marker_findings(root)]
    for path in DERIVED_FILES:
        if not os.path.exists(os.path.join(root, path)):
            problems.append("%s is listed as a generated artifact and does not exist: this check's list is stale, "
                            "so nothing is guarding whatever replaced it" % path)
    return problems


def writer_input_problems(root=ROOT):
    """The publisher's five on the tree the `derive` workflow is handed, before it writes.

    The writer's own precondition, and the one question a master that has only grown its
    corpus can answer: are the five what their generators produce *apart from* the two
    the writer's own steps rewrite? `--raise-floors` and `scripts/compiler_corpus.py
    --write` are what make the floor and the corpus page true again, so this reads them
    as its input (`writer_input`) and refuses everything else — a record that is not the
    sum of its rows, a block behind its record, a rung above its corpus, a marker.

    Its caller is the `derive` workflow, and the tree check in `harness/tests/test_derived.py`
    asks the same question of a master whose corpus has grown: without it, the assertion
    that master's five are re-derivable was false precisely while the writer had not run
    yet, `selftest` was red on that, and `derive` needs a green `selftest`.
    """
    return published_problems(root, publisher=True, writer_input=True) + tree_hygiene(root)


def check(base=None, cwd=None, writer=False, master_push=False):
    """The gate: what this branch changed that it may not.

    `writer` is the `capy/derive` pull request the `derive` workflow opens when master
    refuses its push. It may move the five files `scripts/derive_publish.py` owns and
    nothing else; the markers and the stale-list check below still run. It is granted by
    that branch's name and by nothing else — a branch writes its own commit titles, so a
    title would be a branch exempting itself.

    `master_push` is a push to master, judged by its content and not by who pushed it:
    none of the five is an ordinary landing, exactly all five is the publisher's change
    (a bot's commit and a squash merge of the publisher's pull request are the same
    change), and one of them is refused. When the five land together, each is re-derived
    by `published_problems` before the landing is allowed.
    """
    root = cwd or ROOT
    resolved = judged_base(base, cwd=root)
    # Judged from where this branch diverged, not from where the base has got to: a
    # branch that is behind master holds none of master's newer lines, and a plain
    # two-dot diff from master's tip would read every one of them as this branch
    # deleting them — including the ones a generated file gained. The narrowing is the
    # non-merge case's protection; a merge ref already reads its own `HEAD^1`.
    resolved = git("merge-base", resolved, "HEAD", cwd=root, check=False).stdout.strip() or resolved
    changes = change_set(resolved, cwd=root)
    problems = judged(changes, publisher=writer, master_push=master_push,
                      settled=settled_pages(changes, root) if master_push else ())
    problems.extend(not_text_problems(changes, root))
    # A push carrying the publisher's files, and nothing else, is the publisher's own
    # change; this asks whether each of the five on the tree is what its generator
    # produces, which is the difference between publishing and editing. It runs for a
    # measurement's three as well as for all five, because that is the shape a real
    # landing has.
    context = floor_context(changes, master_push=master_push)
    if context == "publisher" and not problems:
        problems.extend(published_problems(root, publisher=True))
    elif context == "branch":
        # The floors and the cases they count, and nothing else: this tree may not carry
        # the page or the floor that lag behind a corpus it grew, so the branch arm reads
        # the counts and leaves the derived files to the landing.
        problems.extend(published_problems(root, publisher=False, floor_only=True, changes=changes))
    problems.extend(tree_hygiene(root))
    return problems


def corpus_counts(root=ROOT):
    """What the compiler corpus holds: programs, refusal rows, rows carrying a rustc code.

    Counting files needs no compiler, so the writer can raise these floors on the
    same schedule as the conformance ones rather than in the branch that grew the
    corpus.
    """
    base = os.path.join(root, CORPUS)
    programs = 0
    for name in os.listdir(os.path.join(base, "src", "bin")):
        path = os.path.join(base, "src", "bin", name)
        programs += 1 if name.endswith(".rs") or os.path.isfile(os.path.join(path, "main.rs")) else 0
    refusals = sum(1 for name in os.listdir(os.path.join(base, "refusals")) if name.endswith(".rs"))
    coded = 0
    with open(os.path.join(base, "refusals.tsv"), encoding="utf-8") as f:
        for line in f:
            fields = line.split("\t")
            if len(fields) > 1 and fields[1].strip().startswith("E"):
                coded += 1
    return {"min_programs": programs, "min_refusals": refusals, "min_rustc_rows": coded}


def raised_floor(current, held, retired):
    """The rung `--raise-floors` writes, from the rung, the count and the record.

    One function because the writer and the gate that judges the tree it is handed must
    not be able to disagree about what the writer would write: a rung rises to the count
    it measures, and falls only to a count the retired record accounts for.

    **It used to demand the fall and the record match exactly, and that was a deadlock.**
    An overshoot by the writer can never heal, and a floor that cannot heal freezes the
    corpus it is meant to protect: a rung that overshoots its corpus by one leaves every
    branch that touches the corpus under a bound it cannot meet, including one that only
    adds a case, and a reader is told the corpus shrank when it did not. `#1223` wrote
    `min_refusals 268` over a corpus of 267 and the exact identity could never walk it
    back, because the record holds thirty retirements against a one-row drop. So the
    record now has to *cover* the fall rather than name it: the loosening is real — five
    rows retired by five entries would cover a shrink of five — and it is worth it,
    because a ratchet that overshoots once is a ratchet that jams, and every entry it
    spends is still a retirement this tree verifies, case gone and replacement present.
    """
    if held < current and current - held <= retired:
        return held
    return max(current, held)


def raise_corpus_floors(root=ROOT):
    """Write `compiler/corpus/floor.tsv` from what the corpus holds.

    Returns `(counts, changed)`. A rung rises to the count it measures. It falls only
    where the record accounts for the fall: `min_refusals` may drop by up to the number
    of *landed* retirements in `compiler/corpus/retirements.tsv` (each one deletes a
    refusal row and names the program that replaced it), because there the smaller count
    is derived and the record says why. Any other fall is left alone — a corpus that
    genuinely shrank is a decision with a diff of its own, and this writer does not make
    it silently.
    """
    path = os.path.join(root, CORPUS_FLOOR)
    counts = corpus_counts(root)
    with open(path, encoding="utf-8") as f:
        text = f.read()
    lines, seen, changed = [], set(), False
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#") or "\t" not in stripped:
            lines.append(line)
            continue
        key, _, value = stripped.partition("\t")
        key = key.strip()
        seen.add(key)
        try:
            current = int(value.strip())
        except ValueError:
            lines.append(line)
            continue
        held = counts.get(key, current)
        retired = landed_retirements(root) if key == "min_refusals" else 0
        raised = raised_floor(current, held, retired)
        changed = changed or raised != current
        lines.append("%s\t%d" % (key, raised))
    for key in sorted(set(counts) - seen):
        lines.append("%s\t%d" % (key, counts[key]))
        changed = True
    if changed:
        with open(path, "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    return counts, changed


# --- the conflict markers ---------------------------------------------------

# Indented markers are still markers (a conflict inside an indented block keeps the
# indentation), and so is one with nothing after the run of characters.
MARKERS = {"open": re.compile(r"^[ \t]*<{7}(?:[ \t]|$)"), "close": re.compile(r"^[ \t]*>{7}(?:[ \t]|$)")}
SEPARATOR = re.compile(r"^[ \t]*={7}[ \t]*$")


def marker_findings(root=ROOT, paths=None):
    """Lines in tracked files that a merge or a rebase left behind.

    `<<<<<<<` and `>>>>>>>` at the start of a line are nobody's prose, so they are
    findings on their own. `=======` is: a setext heading underline is exactly seven
    `=` characters in a markdown file, so a bare separator is only a finding when the
    same file also carries an opener or a closer — which is what a real conflict block
    always has.
    """
    out = []
    if paths is None:
        paths = [path for path in git("ls-files", cwd=root).stdout.splitlines() if path]
    for path in paths:
        try:
            with open(os.path.join(root, path), encoding="utf-8") as f:
                lines = f.read().splitlines()
        except (OSError, UnicodeDecodeError):
            continue
        found = []
        for number, line in enumerate(lines, start=1):
            kind = None
            for name, pattern in MARKERS.items():
                if pattern.match(line):
                    kind = name
            if kind is None and SEPARATOR.match(line):
                kind = "separator"
            if kind:
                found.append((number, kind, line[:40]))
        if not found:
            continue
        has_pair = any(kind in ("open", "close") for _n, kind, _t in found)
        for number, kind, text in found:
            if kind == "separator" and not has_pair:
                continue
            out.append({"path": path, "line": number, "kind": kind, "text": text})
    return out


# --- the simulation ---------------------------------------------------------

CASE = """// kind = "pass"
// stdout = "%s\\n"
// exit = 0
// ---
fn main() { println!("%s"); }
"""

REFUSAL = """// A construct the table says this build refuses.
fn main() {
    let _ = %s;
}
"""

IDENTITY = {"GIT_AUTHOR_NAME": "derived-merge-simulation", "GIT_AUTHOR_EMAIL": "simulation@invalid",
            "GIT_COMMITTER_NAME": "derived-merge-simulation", "GIT_COMMITTER_EMAIL": "simulation@invalid"}


def is_shallow(root=ROOT):
    """Whether this clone has no history below its tips.

    `simulate` merges the trees two branches would carry, and a shallow clone has
    neither those trees nor the commits that name them: it answers `fatal: unable to
    read tree`. The check is named so the caller can say *which* problem it met — a
    shallow box is an environment, and a red harness lane on one is not a verdict
    (TBE-346).
    """
    done = git("rev-parse", "--is-shallow-repository", cwd=root, check=False)
    return done.stdout.strip() == "true"


def simulate(legacy=False, root=ROOT):
    """Two branches, each adding one corpus case and one refusal, merged both ways.

    Each branch does exactly what a branch does: adds a case file, adds a refusal
    file, and appends the rows that name them. `--legacy` adds what a branch *used to
    have to* add as well — the floor's two rungs raised and the corpus test's exact
    counts moved — which is the layout that made any two such branches conflict.

    The commits are synthetic and never pushed, and CI has no git identity at all,
    so one is named for this clone rather than taken from whoever runs the check.
    """
    if is_shallow(root):
        return {"ok": False, "shallow": True,
                "error": "this checkout is shallow (`git rev-parse --is-shallow-repository` says so): the "
                         "simulation merges the trees of two branches and a shallow clone carries neither them "
                         "nor the commits that name them, so it can prove nothing here. That is an environment, "
                         "not a verdict — run it in a full clone, which CI is (`fetch-depth: 0`)."}
    work = tempfile.mkdtemp(prefix="derived-sim-")
    clone = os.path.join(work, "repo")
    env = dict(os.environ, **IDENTITY)
    try:
        head = snapshot(root)
        cloned = run(["git", "clone", "-q", "--shared", "--no-hardlinks", root, clone])
        if cloned.returncode != 0:
            return {"ok": False, "error": "cannot clone %s: %s" % (root, cloned.stderr.strip())}
        branch_gates = {}
        touched = {}
        for name, seed in (("a", "alpha"), ("b", "beta")):
            git("checkout", "-q", "-B", "sim-" + name, head, cwd=clone)
            _branch_files(clone, name, seed, legacy)
            for argv in (["git", "add", "-A"], ["git", "commit", "-q", "-m", "add %s's case" % name]):
                done = run(argv, cwd=clone, env=env)
                if done.returncode != 0:
                    return {"ok": False, "error": "%s: %s" % (" ".join(argv), done.stderr.strip())}
            # The branch state has to pass the checks CI runs on it, or this
            # simulation is modelling a flow the repository rejects: a branch that adds
            # a program and its row and leaves the page alone is the flow, and a
            # renderer check that demanded the page would make the branch render it —
            # the copy two branches then conflict over.
            branch_gates[name] = _branch_gates(clone, head)
            # What a branch's diff touches, which is the number this arrangement is
            # judged on: a branch that carries a measurement makes every other open
            # branch conflict with it, so the file list is the claim, not a feeling.
            touched[name] = sorted(git("diff", "--name-only", head, cwd=clone).stdout.split())

        orders = []
        for into, source in (("b", "a"), ("a", "b")):
            git("checkout", "-q", "sim-" + into, cwd=clone)
            merged = run(["git", "merge", "--no-ff", "--no-edit", "sim-" + source], cwd=clone, env=env)
            conflicts = sorted({_conflict_path(line) for line in merged.stdout.splitlines()
                                if line.startswith("CONFLICT")} - {None})
            orders.append(dict(into=into, from_branch=source, clean=merged.returncode == 0,
                               conflicts=conflicts, conflict_markers=_markers(clone), **_merged_state(clone)))
            if merged.returncode != 0:
                run(["git", "merge", "--abort"], cwd=clone)
        ok = all(order["clean"] and not order["conflict_markers"] for order in orders)
        coherent = all(order["both_cases"] and order["bijection"] and order["unique_rows"] for order in orders)
        gateable = all(not problems for problems in branch_gates.values())
        carried = sorted({path for paths in touched.values() for path in paths if path in MASTER_ONLY})
        return {"ok": ok and coherent and gateable and not carried, "legacy": legacy, "orders": orders,
                "branches": branch_gates, "touched": touched, "carried": carried}
    finally:
        shutil.rmtree(work, ignore_errors=True)


def snapshot(root=ROOT):
    """A commit of this working tree, so the simulation tests the tree under test.

    In CI that tree is committed and equal to HEAD. Locally it is usually not, and
    the tree that wants this answer is the uncommitted one. `git stash create` would
    be the shorter route and it drops untracked files, which is most of what this
    change adds; a throwaway index does not touch the real one.
    """
    where = tempfile.mkdtemp(prefix="derived-index-")
    env = dict(os.environ, GIT_INDEX_FILE=os.path.join(where, "index"), **IDENTITY)
    tree = None
    for argv in (["git", "add", "-A"], ["git", "write-tree"]):
        done = run(argv, cwd=root, env=env)
        if done.returncode != 0:
            shutil.rmtree(where, ignore_errors=True)
            raise NoBase("%s: %s" % (" ".join(argv), done.stderr.strip()))
        tree = done.stdout.strip()
    shutil.rmtree(where, ignore_errors=True)
    made = run(["git", "commit-tree", tree, "-p", "HEAD", "-m", "chore: the tree under test"], cwd=root, env=env)
    if made.returncode != 0:
        raise NoBase("git commit-tree: " + made.stderr.strip())
    return made.stdout.strip()


def _branch_files(clone, name, seed, legacy):
    """What one branch writes: files of its own, and rows appended to shared ones."""
    def write(relative, body, mode="w"):
        path = os.path.join(clone, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, mode, encoding="utf-8") as f:
            f.write(body)

    write("conformance/corpus/slice/sim_%s_%s.rs" % (name, seed), CASE % (seed, seed))
    write("compiler/corpus/refusals/sim_%s.rs" % name, REFUSAL % ("1 + " if name == "a" else "2 + "))
    write("compiler/corpus/src/bin/sim_%s.rs" % name, 'fn main() { println!("%s"); }\n' % seed)
    write("compiler/corpus/refusals.tsv", "sim_%s.rs\tBUSTY002\t`sim_%s`\n" % (name, name), "a")
    # The row goes into programs.tsv, which is `merge=union`: two branches that each
    # add a program append their own row at the same place and both survive. The page
    # is prose and merges as text, so the branch does not touch it at all.
    write("compiler/corpus/programs.tsv", "sim_%s\tthe %s program the simulation adds\n" % (name, seed), "a")
    if legacy:
        # The repository as it was laid out before this change: no merge attributes,
        # and a branch that grew the corpus moved the floor's rungs itself. Two
        # branches rarely move them to the same number — they add different cases —
        # so this writes a different count on each side, which is the ordinary case.
        attributes = os.path.join(clone, ".gitattributes")
        if os.path.exists(attributes):
            os.remove(attributes)
        floor = os.path.join(clone, "conformance", "floor.json")
        with open(floor, encoding="utf-8") as f:
            document = json.load(f)
        document["min_cases"] += 1 if name == "a" else 2
        document["min_passed"] += 1 if name == "a" else 2
        with open(floor, "w", encoding="utf-8") as f:
            json.dump(document, f, indent=2)
            f.write("\n")
        write("compiler/corpus/Cargo.toml", '[[bin]]\nname = "sim_%s"\npath = "src/bin/sim_%s.rs"\n' % (name, name),
              "a")
        test = os.path.join(clone, "compiler", "crates", "busty-driver", "tests", "corpus_diff.rs")
        with open(test, encoding="utf-8") as f:
            text = f.read()
        for old, new in (("names.len(), 51", "names.len(), 52"), ("entries.len(), 165", "entries.len(), 166"),
                         ("rows.len(), 80", "rows.len(), 81")):
            text = text.replace(old, new, 1)
        with open(test, "w", encoding="utf-8") as f:
            f.write(text)


def _branch_gates(clone, head):
    """The checks CI runs on one branch, run against the simulated branch itself."""
    problems = []
    # Every gate a branch runs, on a branch that adds a case and a program. All three
    # of these have, at some point in this change's review, demanded the writer's round
    # trip of a branch and so closed the branch; the simulation is where that shows up
    # as a red `--simulate` rather than as a red pull request.
    for argv in (["scripts/compiler_corpus.py", "--check"],
                 ["scripts/compiler_corpus.py", "--mutate"],
                 ["scripts/conformance.py", "--check"],
                 ["scripts/conformance.py", "--mutate"],
                 ["scripts/check_derived.py", "--check", "--base", head]):
        done = run(["python3"] + argv, cwd=clone)
        try:
            document = json.loads(done.stdout or "{}")
        except ValueError:
            problems.append("%s printed no JSON: %s" % (" ".join(argv), (done.stderr or done.stdout)[:300]))
            continue
        for problem in document.get("problems") or []:
            problems.append("%s: %s" % (argv[0], problem))
        if not document.get("ok"):
            problems.append("%s: not ok" % " ".join(argv))
    return problems


def simulation_problems(result):
    """What a run of the layout under test is judged by: no conflict, nothing carried."""
    problems = []
    for order in result["orders"]:
        where = "merging %s into %s" % (order["from_branch"], order["into"])
        if not order["clean"]:
            problems.append("%s conflicted in %s" % (where, ", ".join(order["conflicts"]) or "?"))
        if order["conflict_markers"]:
            problems.append("%s left markers in %s" % (where, ", ".join(order["conflict_markers"])))
        if not order["both_cases"]:
            problems.append("%s lost a case: %s" % (where, order["cases"]))
        if not order["unique_rows"]:
            problems.append("%s duplicated a row or a table entry" % where)
        if not order["bijection"]:
            problems.append("%s left the corpus page and src/bin disagreeing" % where)
    for path in result.get("carried") or []:
        problems.append("a simulated branch carries %s, which is written on master" % path)
    for name, branch_problems in (result.get("branches") or {}).items():
        for problem in branch_problems:
            problems.append("simulated branch %s does not pass its own gate: %s" % (name, problem))
    return problems


def control_problems(result):
    """What `--simulate --legacy` is judged by: the conflicts it exists to demonstrate.

    The pre-change layout is the control for the simulation, so the question it answers
    is whether that layout still conflicts in each of `PRE_CHANGE_SHARED`, in both
    orders, with a branch carrying one of them — never whether the tree it writes is
    well-formed, which by construction it is not. Its branch gates failing is the
    evidence, not a finding: a branch that passes its own gate in this layout would be
    a branch the old flow accepted, and then the simulation above it proves nothing.
    """
    problems = []
    for order in result["orders"]:
        where = "merging %s into %s" % (order["from_branch"], order["into"])
        missing = [path for path in PRE_CHANGE_SHARED if path not in order["conflicts"]]
        if missing:
            problems.append("%s no longer conflicts in %s: the pre-change layout is the control for the "
                            "simulation, and a control that has stopped demonstrating leaves it proving nothing"
                            % (where, ", ".join(missing)))
    if "conformance/floor.json" not in (result.get("carried") or []):
        problems.append("a simulated branch no longer carries conformance/floor.json, one of the files the "
                        "pre-change layout made every branch rewrite")
    return problems


def _markers(clone):
    """Files a merge left conflict markers in."""
    found = []
    for base, dirs, files in os.walk(clone):
        dirs[:] = [name for name in dirs if name != ".git"]
        for name in files:
            path = os.path.join(base, name)
            try:
                with open(path, encoding="utf-8") as f:
                    body = f.read()
            except (OSError, UnicodeDecodeError):
                continue
            if "\n<<<<<<< " in body:
                found.append(os.path.relpath(path, clone))
    return sorted(found)


def _conflict_path(line):
    """The path a `CONFLICT (…)` line names, or None for the shapes that name none."""
    for pattern in (r"Merge conflict in (.+?)\s*$", r"CONFLICT \([^)]*\): (.+?)\s*$"):
        match = re.search(pattern, line)
        if match:
            return match.group(1)
    return None


def _program_names(bin_dir):
    """The corpus's programs, the way the corpus test counts them: a file, or a directory with `main.rs`."""
    for name in os.listdir(bin_dir):
        path = os.path.join(bin_dir, name)
        if name.endswith(".rs"):
            yield name[:-3]
        elif os.path.isfile(os.path.join(path, "main.rs")):
            yield name


def _merged_state(clone):
    """What the merged tree holds, read the way the corpus test reads it."""
    corpus = os.path.join(clone, "compiler", "corpus")
    with open(os.path.join(corpus, "refusals.tsv"), encoding="utf-8") as f:
        rows = [line.split("\t")[0] for line in f if line.strip() and not line.lstrip().startswith("#")]
    programs = sorted(_program_names(os.path.join(corpus, "src", "bin")))
    with open(os.path.join(corpus, "programs.tsv"), encoding="utf-8") as f:
        table = [line.split("\t")[0].strip() for line in f
                 if line.strip() and not line.lstrip().startswith("#")]
    cases = sorted(name for name in os.listdir(os.path.join(clone, "conformance", "corpus", "slice"))
                   if name.startswith("sim_"))
    return {"cases": cases, "both_cases": len(cases) == 2,
            "unique_rows": len(rows) == len(set(rows)) and len(table) == len(set(table)),
            "bijection": table and sorted(table) == programs,
            "rows": len(rows), "programs": len(programs), "table": len(table)}


# --- the self-test ----------------------------------------------------------

def mutate():
    """Every rule, fed the change it refuses and the change it must allow."""
    region = "<!-- sim:block (rendered from sim.json by scripts/sim_render.py) -->\nx\n<!-- /sim:block -->\n"
    scoreboard_region = ("<!-- conformance:scoreboard (rendered from conformance/scoreboard.json by "
                         "scripts/conformance.py) -->\nx\n<!-- /conformance:scoreboard -->\n")
    scoreboard_other = scoreboard_region.replace("\nx\n", "\ny\n")
    compat_region = ("<!-- compat:tree (rendered from results/inventory.json by scripts/check_compat_claims.py) "
                     "-->\nx\n<!-- /compat:tree -->\n")
    compat_other = compat_region.replace("\nx\n", "\ny\n")
    other = "<!-- sim:block (rendered from sim.json by scripts/sim_render.py) -->\ny\n<!-- /sim:block -->\n"
    corpus_region = ("<!-- corpus:programs (rendered from compiler/corpus/programs.tsv by scripts/compiler_corpus.py) "
                     "-->\nx\n<!-- /corpus:programs -->\n")
    floor = json.dumps({"min_cases": 10, "min_passed": 9})
    # A landing: every one of the publisher's five files moves, each the way its own
    # writer moves it — the artifact re-measured, the block it renders re-rendered,
    # the floor raised and the corpus page rewritten.
    published = {
        "conformance/scoreboard.json": {"base_text": '{"min_cases": 10}\n', "head_text": '{"min_cases": 11}\n'},
        "conformance/floor.json": {"base_text": floor, "head_text": json.dumps({"min_cases": 11, "min_passed": 9})},
        "README.md": {"base_text": "page\n" + scoreboard_region,
                      "head_text": "page\n" + scoreboard_region.replace("\nx\n", "\ny\n")},
        "compiler/corpus/floor.tsv": {"base_text": "min_programs\t51\n", "head_text": "min_programs\t52\n"},
        "compiler/corpus/README.md": {"base_text": corpus_region, "head_text": corpus_region.replace("\nx\n", "\ny\n")},
        "distance/floor.json": {"base_text": '{"compiled": 10}\n', "head_text": '{"compiled": 11}\n'},
    }
    cases = [
        ("a rendered region edited by hand", True,
         {"README.md": {"base_text": region, "head_text": other}}),
        ("a rendered region carried with its renderer", False,
         {"README.md": {"base_text": region, "head_text": other},
          "scripts/sim_render.py": {"base_text": "x", "head_text": "y"}}),
        ("a rendered region removed", True, {"README.md": {"base_text": region, "head_text": "nothing\n"}}),
        ("a writer-owned region carried with its source", True,
         {"README.md": {"base_text": scoreboard_region, "head_text": scoreboard_other},
          "conformance/scoreboard.json": {"base_text": "{}", "head_text": '{"a": 1}'}}),
        ("a re-measured page carried with its artifact", False,
         {"docs/compat-inventory.md": {"base_text": compat_region, "head_text": compat_other},
          "results/inventory.json": {"base_text": "{}", "head_text": '{"a": 1}'}}),
        ("a region whose marker names no script", True,
         {"README.md": {"base_text": "<!-- sim:block -->\nx\n<!-- /sim:block -->\n",
                        "head_text": "<!-- sim:block -->\ny\n<!-- /sim:block -->\n"}}),
        ("the scoreboard changed alone", True,
         {"conformance/scoreboard.json": {"base_text": "{}", "head_text": '{"a": 1}'}}),
        ("the scoreboard carried with its renderer", True,
         {"conformance/scoreboard.json": {"base_text": "{}", "head_text": '{"a": 1}'},
          "scripts/conformance.py": {"base_text": "x", "head_text": "y"}}),
        ("the scoreboard carried with an unrelated committed file", True,
         {"conformance/scoreboard.json": {"base_text": "{}", "head_text": '{"a": 1}'},
          "conformance/floor.json": {"base_text": "{}", "head_text": "{}"}}),
        ("a floor raised by a branch", True,
         {"conformance/floor.json": {"base_text": floor,
                                     "head_text": json.dumps({"min_cases": 11, "min_passed": 9})}}),
        ("a floor lowered by a branch", True,
         {"conformance/floor.json": {"base_text": floor,
                                     "head_text": json.dumps({"min_cases": 9, "min_passed": 9})}}),
        ("the corpus floor carried with its count", True,
         {"compiler/corpus/floor.tsv": {"base_text": "min_programs\t51\n", "head_text": "min_programs\t51\nmin_refusals\t3\n"}}),
        ("a corpus floor raised by a branch", True,
         {"compiler/corpus/floor.tsv": {"base_text": "min_programs\t51\n", "head_text": "min_programs\t52\n"}}),
        # The one shape in which a branch may move the floor: beside the script that
        # derives it. The rungs themselves are then checked against that script on the
        # tree (`published_problems`), so the licence bought here is for the file, never
        # for a number.
        ("the corpus floor carried beside the script that derives it", False,
         {"compiler/corpus/floor.tsv": {"base_text": "min_programs\t51\n", "head_text": "min_programs\t52\n"},
          "scripts/check_derived.py": {"base_text": "x", "head_text": "y"}}),
        ("a case added and nothing else", False,
         {"conformance/corpus/slice/new.rs": {"base_text": None, "head_text": "fn main() {}"}}),
        ("a refusal row appended", False,
         {"compiler/corpus/refusals.tsv": {"base_text": "a.rs\tBUSTY002\t`a`\n",
                                           "head_text": "a.rs\tBUSTY002\t`a`\nb.rs\tBUSTY002\t`b`\n"}}),
        # The publisher's exemption, both halves: the writer's own five files move as
        # a landing, and the same change set carrying one code file is refused. Both
        # are needed — a rule that allowed everything would pass the first, and a rule
        # that allowed nothing would pass the second, so together they say the rule
        # names a set rather than a caller.
        ("a publisher's own five files", False, published, True),
        ("a publisher's five files plus one code file", True,
         dict(published, **{"compiler/driver/src/main.rs": {"base_text": "fn old() {}\n",
                                                            "head_text": "fn new() {}\n"}}), True),
        # A promotion is one act in two halves — the case's header and the record row
        # that says why it moved — so the pair travels with the five and either half
        # alone does not. Without the row the case is a line of code beside a
        # measurement; without the case the row names a file the change set never moved.
        ("a publisher's five files plus the case its promotion row names", False,
         dict(published, **{PROMOTED: {"base_text": "# case\tnow_passes\n",
                                       "head_text": "# case\tnow_passes\n"
                                                    "conformance/corpus/vec/x_refused.rs\tnow_passes\n"},
                            "conformance/corpus/vec/x_refused.rs": {"base_text": "old", "head_text": "new"}}), True),
        ("a publisher's five files plus a case no promotion row names", True,
         dict(published, **{"conformance/corpus/vec/x_refused.rs": {"base_text": "old", "head_text": "new"}}), True),
        # A push to master, by content: none of the five is an ordinary landing, all
        # five is the publisher's change whoever pushed it, and anything in between is
        # the hand-edited artifact. The re-derivability of the five is a separate
        # question — it needs the tree, so `published_problems` asks it.
        ("an ordinary landing, touching none of the publisher's five", False,
         {"compiler/driver/src/main.rs": {"base_text": "fn old() {}\n", "head_text": "fn new() {}\n"}},
         False, True),
        # The census floor is a measurement of its own group: a raise from the trunk's own
        # census must land without a corpus re-measure, and half the record beside it is
        # still the hand edit the rule is about.
        ("a push carrying the census floor alone is a measurement", False,
         {"distance/floor.json": published["distance/floor.json"]}, False, True),
        ("a push carrying the census floor beside half the record", True,
         {"distance/floor.json": published["distance/floor.json"],
          "conformance/scoreboard.json": published["conformance/scoreboard.json"]}, False, True),
        ("a push touching one of the publisher's five", True,
         {"conformance/floor.json": {"base_text": floor,
                                     "head_text": json.dumps({"min_cases": 11, "min_passed": 9})}},
         False, True),
        ("a push touching all five, whoever pushed it", False, published, False, True),
        ("a measurement's own three: the record, its block and the floor", False,
         {key: published[key] for key in ("conformance/scoreboard.json", "README.md", "conformance/floor.json")},
         False, True),
        ("a push touching the rendered block alone", True,
         {"README.md": published["README.md"]}, False, True),
        ("a push touching the corpus floor alone", True,
         {"compiler/corpus/floor.tsv": published["compiler/corpus/floor.tsv"]}, False, True),
        ("a push touching all five plus one code file", True,
         dict(published, **{"compiler/driver/src/main.rs": {"base_text": "fn old() {}\n",
                                                            "head_text": "fn new() {}\n"}}), False, True),
        ("a push touching all five plus the case its promotion row names", False,
         dict(published, **{PROMOTED: {"base_text": "# case\tnow_passes\n",
                                       "head_text": "# case\tnow_passes\n"
                                                    "conformance/corpus/vec/x_refused.rs\tnow_passes\n"},
                            "conformance/corpus/vec/x_refused.rs": {"base_text": "old", "head_text": "new"}}),
         False, True),
        ("a landing that documents a page's prose beside its code", False,
         dict({"compiler/corpus/README.md": {"base_text": "intro\n" + corpus_region + "a sentence\n",
                                            "head_text": "intro\n" + corpus_region + "a longer sentence\n"},
               "compiler/driver/src/main.rs": {"base_text": "fn old() {}\n", "head_text": "fn new() {}\n"}}),
         False, True),
        ("a landing that hand-edits a page's rendered region", True,
         dict({"compiler/corpus/README.md": {"base_text": corpus_region,
                                            "head_text": corpus_region.replace("\nx\n", "\ny\n")},
               "compiler/driver/src/main.rs": {"base_text": "fn old() {}\n", "head_text": "fn new() {}\n"}}),
         False, True),
        ("a push carrying the record alone when its page already renders it", False,
         {"conformance/scoreboard.json": published["conformance/scoreboard.json"]}, False, True,
         {"README.md"}),
    ]
    results = []
    for name, expected, change, *rest in cases:
        problems = judged(change, publisher=bool(rest and rest[0]),
                          master_push=bool(len(rest) > 1 and rest[1]),
                          settled=(rest[2] if len(rest) > 2 else ()))
        results.append({"rule": name, "expected": expected, "failed": bool(problems),
                        "ok": bool(problems) == expected, "problems": problems})
    # The binary rule is its own pass over a change set, so it gets its own fictions:
    # a corpus fixture is a file the corpus compares byte for byte, and any other path
    # with no text in it is the artifact this gate exists to name.
    fixtures = {"macros/sim_blob/blob.bin"}
    for name, expected, path, fixture in (
        ("a corpus fixture with no text in it", False, CORPUS_CONFORMANCE + "/macros/sim_blob/blob.bin", True),
        ("a binary that is no case's fixture", True, CORPUS_CONFORMANCE + "/macros/sim_blob/blob.bin", False),
        ("a binary outside the corpus", True, "compiler/target/debug/stray.o", True),
    ):
        change = {path: {"base_text": None, "head_text": None, "not_text": True}}
        problems = not_text_problems(change, fixtures=fixtures if fixture else set())
        results.append({"rule": name, "expected": expected, "failed": bool(problems),
                        "ok": bool(problems) == expected, "problems": problems})
    return results


def report(ok, problems, text, extra=None, notes=()):
    if text:
        for note in notes:
            print(note)
        print("ok" if ok else "not ok")
        for problem in problems:
            print("  " + problem)
    else:
        out = dict(extra or {})
        out.update({"ok": ok, "problems": problems})
        print(json.dumps(out, indent=2, sort_keys=True))
    return 0 if ok else 2


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    what = ap.add_mutually_exclusive_group()
    what.add_argument("--check", action="store_true", help="judge this branch against its merge base (default)")
    what.add_argument("--simulate", action="store_true", help="two concurrent pull requests, merged in both orders")
    what.add_argument("--mutate", action="store_true", help="prove each rule fails on the change it guards")
    what.add_argument("--markers", action="store_true",
                      help="tracked files a merge or a rebase left conflict markers in (the default of --check too)")
    what.add_argument("--raise-floors", action="store_true",
                      help="the writer: raise compiler/corpus/floor.tsv to what the corpus holds")
    what.add_argument("--writer-input", action="store_true",
                      help="the writer's precondition: judge this tree as the one the `derive` workflow is handed, where "
                           "a floor under its corpus and a corpus page behind it are that job's own next steps and "
                           "not findings. A rung above its corpus is still a finding, and no branch's gate runs "
                           "this way")
    ap.add_argument("--legacy", action="store_true",
                    help="with --simulate: the control — add what a branch had to write before this change, and "
                         "judge it by whether the files that layout shared still conflict, never by how this "
                         "tree is formed. Green here means the control still demonstrates; a red here means the "
                         "simulation above it has stopped proving anything")
    ap.add_argument("--writer", action="store_true",
                    help="this caller is the `capy/derive` pull request the derive workflow opens when master refuses its "
                         "push: the publisher's own five files and nothing else, granted by that branch's name and "
                         "never inferred from a commit title, which a branch writes for itself")
    ap.add_argument("--master-push", action="store_true",
                    help="this change set is a push to master: judged by its content — none of the publisher's five "
                         "files is an ordinary landing, exactly all five is the publisher's own change and each is "
                         "re-derived, anything in between is refused. Who pushed it is not part of the rule")
    ap.add_argument("--base", help="the revision to judge against (default: origin/master)")
    ap.add_argument("--repo", default=ROOT, help="the repository to simulate in")
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    args = ap.parse_args(argv)

    try:
        if args.mutate:
            results = mutate()
            problems = ["%s: expected %s" % (row["rule"], "a failure" if row["expected"] else "no failure")
                        for row in results if not row["ok"]]
            return report(not problems, problems, args.text, {"mutations": results})
        if args.simulate:
            result = simulate(legacy=args.legacy, root=args.repo)
            if "error" in result:
                report(False, [result["error"]], args.text, {"simulation": result})
                # 4 is this script's "the clone cannot answer", not "the branch is wrong".
                return 4 if result.get("shallow") else 2
            if args.legacy:
                # The control, and this branch of the CLI is what says so: `ok` answers
                # whether the pre-change layout still conflicts, not whether this tree
                # is well-formed, and every line is prefixed `control:` so that a log
                # holding this under a real verdict cannot be read as one. `--text` is
                # how CI runs it, and the JSON key is `control` rather than
                # `simulation` for the same reason.
                problems = control_problems(result)
                notes = ["control: merging %s into %s conflicted in %s — as designed, this layout is what the "
                         "simulation above it exists to avoid"
                         % (order["from_branch"], order["into"], ", ".join(order["conflicts"]) or "nothing")
                         for order in result["orders"]]
                notes.append("control: a branch carries %s — as designed"
                             % (", ".join(result.get("carried") or []) or "no artifact"))
                return report(not problems, problems, args.text, {"control": {
                    "expected": list(PRE_CHANGE_SHARED),
                    "carried": result.get("carried") or [],
                    "orders": [{"into": order["into"], "from_branch": order["from_branch"],
                                "clean": order["clean"], "conflicts": order["conflicts"]}
                               for order in result["orders"]]}}, notes)
            problems = simulation_problems(result)
            notes = ["simulation: merging %s into %s merged cleanly, %d programs and %d rows after it, and a "
                     "branch carries no artifact" % (order["from_branch"], order["into"], order["programs"], order["rows"])
                     for order in result["orders"]]
            return report(result["ok"] and not problems, problems, args.text, {"simulation": result}, notes)
        if args.raise_floors:
            counts, changed = raise_corpus_floors()
            return report(True, [], args.text, {"corpus": counts, "raised": changed})
        if args.writer_input:
            problems = writer_input_problems(ROOT)
            return report(not problems, problems, args.text, {"context": "writer-input"})
        if args.markers:
            findings = marker_findings(ROOT)
            problems = ["%s:%d carries a merge marker: %s" % (row["path"], row["line"], row["text"])
                        for row in findings]
            return report(not problems, problems, args.text, {"markers": findings})
        base = judged_base(args.base)
        problems = check(args.base, writer=args.writer, master_push=args.master_push)
        return report(not problems, problems, args.text, {"base": base})
    except NoBase as e:
        if args.text:
            print("cannot resolve the base: %s" % e)
        else:
            print(json.dumps({"ok": False, "problems": [str(e)]}, indent=2))
        return 4


if __name__ == "__main__":
    sys.exit(main())
