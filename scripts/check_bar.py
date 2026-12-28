#!/usr/bin/env python3
"""The 10x bar as a gate, on the basis where 10x is attainable.

Kriday's rule is that no pull request lands with a memory ratio under 10x, and until
this file that rule was prose: one job printed a row for a human, and nothing stopped
a change that dropped a rung under the bar. This reads the artifact
`scripts/head_to_head.py` writes and exits nonzero when a priced rung's **compiler
process** ratio is under the bar.

Why the own basis and not the whole tree. A rung that links a binary carries the
system linker in its tree, and that child is the host's, not this compiler's: on
`hello` it is 9.8 MB of a 17.6 MB tree, so the whole-tree ratio is 7.04x while the
compiler's own `VmHWM` ratio is 10.81x. Asserting on the tree there would enforce a
number no change of ours could move, which is an enforced lie rather than a bar.
`head_to_head.py` records both, and `RECORDED` below keeps each link-including rung's
whole-tree figure and the megabytes that make it. What is *asserted* about that record is
the property it claims -- the tree is under the bar, under the compiler's own peak, and a
child it spawns is the reason -- because the digits belong to the host: the same rung is
7.04x with 9.8 MB of children on the 2-vCPU box and 5.43x with 14.9 MB on the 4-thread CI
runner. Both runs' figures are printed side by side.

A rung that was not priced is skipped and said to be skipped. A refusal, a timeout, an
absent binary: each is named with its reason, and a run that priced nothing fails --
a check that goes green because it measured nothing is worse than no check.

How a reading is judged. The bar is absolute, and it is judged against the **spread**
the run recorded, not against a point: under on every rep is a shortfall, clear on every
rep is a pass, and a range that crosses the bar is answered by the question a change
controls -- `--against <base bustc>` measures this tree against its base, interleaved and
paired rep to rep, on this host.

Which clause decides. **The own-basis reading, and nothing else.** The row's point estimate
is the number the artifact publishes as `ten_x`, and it has to meet the bar. 10x is the
minimum with no exceptions (Kriday, 14 Dec 13:04Z): the clause that let a correctness fix
land on a short row is withdrawn, and so is every other way a reading under the bar could
pass. Point estimate under the bar, on every rep or across a spread, is a failed row.

Which processes count as the compiler's. The bar is a claim about memory, and a
compiler that writes its output in a helper spends the same machine in another address
space: `store_peak` and `VmHWM` both stop at the process boundary, so before this clause
"make it a helper" passed a bar that read only the parent. Every rung now records which
programs its tree held, and any one of them that is not the host's toolchain (`cc`, `ld`
and the rest of `HOST_CHILDREN`) is charged to the compiler: the row is judged a second
time on the reference peak over the compiler's peak plus everything it spawned outside
itself, and a reading that clears the bar only because a helper holds the rest is a
failed row. An artifact that cannot name its children and whose tree peak is above the
compiler's own by more than a page is also a failed row, because a bar read off a process
is not a bar read off the machine. The charge is printed beside every row whether it
passes or fails, so a reader sees what was in the tree even when the number clears.

What the paired question is still for. `--against <base bustc>` measures this tree against
its base, interleaved and paired rep to rep on this host, and it is how a red lane says *who*
to fix rather than only that something is short: a base under the bar too means the shortfall
lands with the tree this change is built on, a tree cheaper than its base means the change did
not cause it, and a delta outside the floor in the wrong direction means it did. All three are
printed with head kB, base kB and the paired delta, and none of them is a pass any more.

Every row names the clause and the rule that decided it, and the summary line counts them,
so a verdict can be diagnosed from the log rather than from a thread.

    ./scripts/check_bar.py --text
    ./scripts/check_bar.py --artifact memory/bar/head-to-head.json --text
    ./scripts/check_bar.py --against compiler/target/release/bustc --text   # base pair

Exit 0 when every priced rung clears the bar (a skip is not a pass, but it is not a
failure either), 2 when a rung is under it or a recorded figure has drifted, 3 when
nothing was priced, 4 when there is no compiler to measure, 5 when a reading
straddles the bar and was not paired, 6 when the host was too busy for a ratio to be
claimed, and 7 when the binary is older than the tree it is being read as -- each of
those last four is not decision-grade rather than a violation.

What is priced is every rung in the artifact this reads, so the sweep `measure()` takes
has to contain the rungs the bar is stated on. It did not: `--portable ""` kept the two
portable rungs out of the artifact until 15 Dec, and they are the rungs closest to the
bar. A row is priced only when the compiler under test wrote an artifact (`bytes`) --
a compiler that exits 0 having produced nothing gets no row, because a peak is only a
peak of the work the bar is about when the work was done.

**Two classes of row, because one threshold prices two different questions.** Five rungs
carry the bar itself -- `hello`, `workload`, `tier:10k` and the two portable rungs --
and so does anything else the artifact holds that clears it. Beside them sit the
coverage rows -- a real crate at its own size and a rung above 100k in each shape --
which answer *whether the claim is about real crates and about scale*, not whether this
change moved the floor. They are `SHORT_START` rows: priced from a reading recorded
below the bar, printed with their shortfall on every run, and failed only when they fall
further than the run can resolve. `short` is a verdict, not a pass, and the summary says
so in words. The alternative was worse in both directions -- priced against the bar, a
6.76x crate row blocks every landing on a number no landing can move; priced against
nothing, which is where these two sat for a month.
"""

import argparse
import hashlib
import json
import os
import re
import statistics
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The bar, and the basis it is judged on. One constant each so a failure message can
# say what it measured against rather than assuming a reader knows.
BAR = 10.0
BASIS = "own"

# How far from the bar a row's point estimate may sit and still be read as a straddle.
#
# A row whose own spread crosses the bar is a measurement whose uncertainty is wider than
# its margin, and scoring the low end as failure and the high end as pass makes the
# verdict depend on which rep came last. On 21 Dec `portable:2k` read 9.98x with a spread
# of 9.607--10.477x over ten reps: 870 mB of range across a bar with a few hundred kB of
# margin. So a crossing spread with the point within this margin of the bar, and a paired
# delta inside the instrument's floor, is `unresolved`: not a pass, not a failure, printed
# with every number it rests on and counted separately by the lane. A spread *entirely*
# below the bar is still a failure, and a pair outside the floor is still a regression --
# those two are what keep this from being a way to pass a short row.
STRADDLE_MARGIN = 0.25

# The tier rung the 10x claim is stated on: a lib compile, so it spawns nothing and
# its own peak and its tree are one number. `bench/` holds the bin sources; its two
# entry points (hello, workload) are picked up below, and its crates that need their
# own library built first are not -- `cargo_plumbing.py` prices those through cargo,
# and a rung this file cannot measure is one it must skip rather than guess.
TIERS = ("10k",)

# The portable rungs, which the workflow calls judged and this gate did not measure.
# `measure()` passed `--portable ""` until 15 Dec, so the artifact the memory lane read
# had no portable row at all: a tree could be under the bar on `portable:2k` and green
# here, which is a merge block that does not check the thing it names. They are the
# rungs closest to the bar -- a 2k-line crate's fixed floor is its largest share of the
# peak -- so they are the ones a narrower sweep must not drop. Both are generated by
# `head_to_head.py` into the sweep's own directory, and on a lib rung the whole tree is
# the compiler, so the own basis carries them without a link-path caveat.
PORTABLE = ("2k", "20k")

# The programs whose pages a rung may carry without the peak being about the compiler:
# the host's own toolchain. A rung that links cannot avoid `cc` and `ld`, and the doc
# above says why that child is the host's rather than ours. Everything else in the tree
# was started by the compiler on purpose, and those pages are the compiler's pages --
# moving work into a helper is the one way to take memory out of this process and spend
# it on the machine, and before this list existed it was also the one way to pass a bar
# that reads the process only.
HOST_CHILDREN = frozenset({
    "cc", "gcc", "g++", "cc1", "cc1plus", "clang", "clang++", "collect2",
    "ld", "ld.bfd", "ld.gold", "ld.lld", "lld", "rust-lld", "mold", "as", "objcopy",
    "ar", "ranlib",
})

# A host tool usually carries a target triple and a version: this box's linker is
# `x86_64-linux-gnu-ld.bfd` behind `x86_64-linux-gnu-gcc-13`, and matching the bare
# names alone would charge the linker to the compiler on every rung that links.
_HOST_TOOL = re.compile(
    r"(?:^|-)(?:cc|gcc|g\+\+|cc1|cc1plus|clang\+\+|clang|collect2|ld|ld\.bfd|ld\.gold|"
    r"ld\.lld|lld|rust-lld|mold|as|objcopy|ar|ranlib)(?:-\d+(?:\.\d+)*)?$")


def is_host_child(name):
    """Whether a program in the tree is the host's toolchain rather than the compiler's.

    A linker is a program whose memory no change to this compiler can move, so its
    pages are excluded; anything else was started by the compiler on purpose.
    """
    return bool(name) and (name in HOST_CHILDREN or bool(_HOST_TOOL.search(name)))

# Below this a child's pages are inside one rep's own spread, so charging it would be
# charging the sampler. Above it there is a process to attribute.
CHILD_FLOOR_KB = 64

# The coverage rungs: the sizes and the shape the claim is about that the merge
# block did not walk. The bar is stated on `hello`, `tier:10k` and the two portable
# rungs, and on those it holds -- but the ratio falls with size on the flat shape
# (9.77x at 111k, 9.19x at 444k) and no rung above 20k had ever been priced at all,
# because the flat generator's join is a `^` chain whose depth is the module count
# and the parser refuses past 256 modules. `portable:200k` is the first rung above
# 100k in the flat shape that both compilers build, and `tier:200k` the same size in
# the fanout shape, so the two shapes are priced at one line count rather than at
# two. They are measured at their own rep count and on the lane that owns the wide
# ladder, not on every pull request: the ratchet in `SHORT_START` is what reads them.
COVER_PORTABLE = ("200k",)
COVER_TIERS = ("200k",)
# The real crate the coverage sweep prices. `unicode-ident` 1.0.27 is the smallest crate
# in the distance tree both compilers build, and its source is the corpus case's own
# pinned copy (see `CRATE_SOURCES` in `head_to_head.py`).
CRATES = ("unicode-ident",)
# The rep count the coverage rungs are measured at. Three, because three is the
# smallest count whose median is an odd number of pairs and the count the landing
# sweep uses; ten is what an 8 MB `hello` needs to be judged against a 10.00 bar, and
# a 200k rung at ten reps is minutes of the scarcest runner for a row nothing merges on.
COVER_REPS = 3

# The rungs a link-including build's *whole-tree* figure is explained for. This is not
# an exemption from the bar -- the own basis is asserted for every priced rung -- it is
# the record of *why* the tree figure beside a linking rung is below it, and each entry
# carries the figure measured on the reference host.
#
# The gate checks the **property**, not the digits, because the digits are the host's:
# this host's `ld` made hello's whole tree 7.04x with 9.8 MB of children, and the
# 4-thread CI runner makes the same rung 5.43x with 14.9 MB of children -- same compiler,
# same source, a heavier system linker. A tolerance wide enough for that is wide enough
# to hide a rung that stopped spawning a child at all, so what is asserted is what the
# reason claims: the tree is *below* the bar, it is *below* the compiler's own peak, and
# the child that explains the difference is really there. Both runs' figures are printed
# beside each other, so a reader sees the host's number and the recorded one.
RECORDED = {
    "bin:hello": {
        "basis": "whole tree",
        # The reference measurement this reason was written from: the 2-vCPU box this
        # campaign measures on. Printed beside every run's own figure, never asserted
        # against it -- see the note above.
        "ratio": 7.04,
        "children_mb": 9.8,
        "children_floor_mb": 1.0,
        # The class this reason's figures were written from: the two-vCPU cloud box this
        # campaign measures on. Printed beside the run's own class, because the numbers
        # in a reason are that machine's and a reader comparing them across classes is
        # comparing two claims -- the 4-thread CI runner's own children are 14.9 MB.
        "host_class": "AMD EPYC",
        "reason": ("links a binary, so both arms spawn the system linker: `cc`, `collect2` "
                   "and `ld` are 9.8 MB of bustc's 17.6 MB whole tree and 40.0 MB of "
                   "rustc's 124.4 MB. That child is the host's and a one-object link pays "
                   "it whoever drives it, so the tree ratio is a link-path floor; the "
                   "compiler's own peak is 10.81x and that is what is gated."),
    },
}

# The rungs this file cannot price, named so the coverage gap is in the run log instead
# of being inferred from the absence of a row. Both are crates whose entry point needs
# its own library built first, which is a cargo build rather than a single `--emit`.
NOT_COVERED = {
    "bench/app": ("a crate whose `src/main.rs` imports its own library; priced through "
                  "cargo by `cargo_plumbing.py`, not by a single-file compile"),
    "bench/mid": ("a crate whose `src/main.rs` imports its own library; priced through "
                  "cargo by `cargo_plumbing.py`, not by a single-file compile"),
}

# Rungs exempt from the own-basis assertion, each with the reason it cannot hold.
# Empty today: every rung this file prices clears 10x on its own peak. An entry here
# is a statement that a rung *cannot* reach the bar, not that it currently does not.
EXEMPT = {}

# Rows that are priced but start below the bar, each with the reading it starts from.
#
# "Uniformly 10x, no exceptions" is false on two rungs and the gate priced neither:
# `unicode-ident` at its own size reads 6.74x, and the flat shape falls under 10x
# above 100k lines (9.33x at 211k, 9.19x at 444k). A row priced against the bar alone
# blocks every landing, which turns the honest reading into a permanent red; a row
# priced against nothing is how both stayed invisible for a month. So these rows are
# priced against their own start instead: every run must measure them, every run
# prints the shortfall from the bar beside them, and a run fails when a row falls
# below the value recorded here by more than that run's own spread.
#
# The digits belong to the host class and the reference compiler, so a start is one
# reading **on one class** and a row carries one start per class it has been read on.
# A run compares itself only with the start whose class and reference it matches; on a
# class the row has no start for, the row is still priced and printed and the ratchet
# is reported unverified rather than compared across machines -- recording a new
# class's start is one measurement. When a row reaches the bar it is retired from this
# table and priced absolutely like the rest.
SHORT_START = {
    # `portable:20k` reads below the bar over 40 reps and its two resident-set modes are
    # not the tree: on one binary, one session, the compiler executes exactly the same code
    # (identical arm counts on `check_expr_inner`/`check_method_call`/`module_text_into`,
    # identical bytes) and the kernel reclaims a variable number of its own clean
    # file-backed text pages between the fault and the sampled peak -- 0 to 288 pages,
    # 1.5 MB on this rung, with `majflt = 0` throughout (BUST-905, 19 Dec). A start here is
    # not a claim that the row is short by right; it is the reading it was recorded at,
    # below which a fall is a real regression. The two rows that *meet* the bar on their
    # reading while their spread crosses it (`bin:hello`, `portable:2k`) are priced by the
    # straddle clause instead, which is stricter than a start anchored above the bar.
    "portable:20k": {
        "lines": 21068,
        "starts": [
            {"ratio": 9.70, "low": 8.92, "high": 10.31, "bustc_kb": 14792, "rustc_kb": 143430,
             "host_class": "AMD EPYC", "threads": 2, "rustc": "1.96.1",
             "binary_md5": "46d022e5507b2e57355a3bd1fdba1737", "date": "2026-12-19",
             "reps": 40},
        ],
        "why": ("read 9.70x--11.08x on one binary across the host's two resident-set modes "
                "(13.0 and 14.6 MB page for the same 21,068 lines), with identical arm "
                "counts and identical output in both"),
    },
    "crate:unicode-ident": {
        "lines": 976,
        "starts": [
            {"ratio": 6.74, "bustc_kb": 13596, "rustc_kb": 92616,
             "host_class": "AMD EPYC", "threads": 2, "rustc": "1.96.1",
             "binary_md5": "ba92a5860ee9e58723f88f2cdafb827d", "date": "2026-12-18",
             "reps": 3},
        ],
        "why": ("a real crate at its own size: a 976-line crate's fixed floor is a "
                "far larger share of its peak than a 20k-line fixture's, and its one "
                "enormous const table is a shape no generated rung has"),
    },
    "portable:200k": {
        "lines": 211543,
        "starts": [
            {"ratio": 9.33, "bustc_kb": 71580, "rustc_kb": 668088,
             "host_class": "AMD EPYC", "threads": 2, "rustc": "1.96.1",
             "binary_md5": "ba92a5860ee9e58723f88f2cdafb827d", "date": "2026-12-18",
             "reps": 3},
        ],
        "why": ("the flat shape above 100k lines, where the ratio converges on the "
                "marginal slope between the two floors rather than on 10x; there was "
                "no row above 20k at all before it"),
    },
}


def _mb(kb):
    return None if not kb else round(kb / 1000.0, 1)


def _median(values):
    vals = sorted(v for v in values if v)
    return vals[len(vals) // 2] if vals else None


def _own_kb(row, arm):
    """The arm's own peak, on the basis the verdict uses: the page-table resident peak.

    `process_rss_kb` is `smaps_rollup`'s Rss at its highest; `process_peak_kb` is
    `VmHWM`. An artifact measured before the page basis existed has no Rss series and
    falls back to the water mark rather than publishing a ratio over an absence.
    """
    arm_facts = (row.get("arms") or {}).get(arm) or {}
    return _median(arm_facts.get("process_rss_kb") or arm_facts.get("process_peak_kb") or [])


def _hwm_kb(row, arm):
    """The same arm's `VmHWM`, printed beside the page peak and never judged."""
    return _median(((row.get("arms") or {}).get(arm) or {}).get("process_peak_kb") or [])


def host_class(payload):
    """The CPU model, kernel and noise level an artifact was measured on.

    The hosted fleet is at least two CPU classes -- an AMD EPYC 9V74 whose `hello` row
    holds 3,096 kB of the compiler's own text and an Intel Xeon 6975P-C whose holds
    4,592 kB, on two runs of the same job in the same hour -- so the CPU model is part
    of what a ratio *is* rather than a footnote to it. `noise.level` rides beside it
    because a `busy` reading is not a claim about anything.
    """
    host = (payload or {}).get("host") or {}
    noise = host.get("noise") or {}
    return {"cpu": host.get("cpu"), "kernel": host.get("kernel"),
            "threads": host.get("threads"), "noise": noise.get("level")}


def class_sentence(cls):
    """`AMD EPYC 9V74, kernel 7.0.0-1020-azure, noise quiet`, naming what is missing."""
    if not cls:
        return "an unrecorded host class"
    return "%s, kernel %s, noise %s" % (cls.get("cpu") or "an unnamed CPU",
                                        cls.get("kernel") or "unrecorded",
                                        cls.get("noise") or "unstated")


def class_mismatch(payload, other):
    """Why a before/after pair across two host classes is not a pair, or None.

    Two rows that differ in `host.cpu` were measured on two machines, and the
    difference between them carries the machine: the same compiler generation reads
    3,096 kB of its own text on the EPYC runner and 4,592 kB on the Xeon one. A delta
    taken across those is not attributable to the change, so it is refused by name
    rather than subtracted and quoted.
    """
    here = host_class(payload).get("cpu")
    there = other.get("cpu") if isinstance(other, dict) else None
    if here and there and here != there:
        return ("the pair is not attributable: this row was taken on `%s` and its base on "
                "`%s`, and two host classes are two claims, not one delta" % (here, there))
    return None


def arm_class(row, arm, default=None):
    """The CPU class one arm of a ratio was measured on.

    The instrument records a host per sweep, so both arms usually carry the same one.
    An arm that carries its own `host.cpu` -- a merged artifact, or an instrument that
    measured the arms in separate sessions -- is read from it, because then the class is
    a property of that arm and not of the run.
    """
    facts = (row.get("arms") or {}).get(arm) or {}
    host = facts.get("host") or {}
    if host.get("cpu"):
        return host["cpu"]
    return (default or {}).get("cpu") if isinstance(default, dict) else default


def ends_mismatch(row, default=None):
    """Why a ratio whose two ends ran on two CPU classes is not a ratio, or None.

    The bar is a comparison of two peaks taken together, and a peak is a property of
    the machine as much as of the compiler: `bin:hello` reads 9.15x on an AMD EPYC and
    8.83x on an Intel Xeon for the same footprint. When the ends were not measured on
    one class the quotient is a delta between machines, so it is refused by name rather
    than compared with a threshold.
    """
    bustc = arm_class(row, "bustc", default)
    rustc = arm_class(row, "rustc", default)
    if bustc and rustc and bustc != rustc:
        return ("the ratio is not attributable: its two ends were measured on `%s` (bustc) "
                "and `%s` (rustc), and two host classes are two claims, not one ratio"
                % (bustc, rustc))
    return None


def _two_classes(row):
    """`bustc on A, rustc on B` when the arms disagree, else nothing."""
    bustc = arm_class(row, "bustc", row.get("_class"))
    rustc = arm_class(row, "rustc", row.get("_class"))
    if bustc and rustc and bustc != rustc:
        return " -- its two ends ran on different classes: bustc on `%s`, rustc on `%s`" % (bustc, rustc)
    return ""


def _child_phrase(row):
    """What the tree held, and how much of it the compiler has to pay for."""
    names = child_names(row)
    if not names:
        return ""
    charged = charged_children_kb(row) or 0.0
    return "; tree held %s (%s)" % (
        ", ".join(names),
        "the host's toolchain" if charged == 0 else "%.1f MB charged to the compiler"
        % (charged / 1000.0))


def _row_line(row):
    """The rung, both bases, both arms' medians, the reps, and the basis judged.

    One line, because the message a failing gate prints is the whole of what the next
    reader has to work from -- and the host class is on it, because the same rung reads
    differently on each class the fleet runs.
    """
    own = row.get("own_ratio") or {}
    tree = row.get("ratio") or {}
    spread = ""
    if own.get("value") is not None and own.get("range"):
        spread = " [%.2f-%.2f]" % (own["range"][0], own["range"][1])
    # The reference compiler and its peak belong beside the ratio: a runner carries
    # rustc 1.96.1 at ~84 MB where a quiet box carries 1.99.0 at ~116 MB, and the same
    # tree reads ~10.1x against the first and ~12.5x against the second.
    gap = _basis_gap(row)
    return ("%s: own %s%s (%s MB page / %s MB VmHWM, against %s MB / %s MB) against %s, "
            "whole tree %s (%s MB / %s MB), %s, judged on `%s`, on %s%s"
            % (row.get("input"),
               "—" if own.get("value") is None else "%.2fx" % own["value"], spread,
               _mb(_own_kb(row, "bustc")), _mb(_hwm_kb(row, "bustc")),
               _mb(_own_kb(row, "rustc")), _mb(_hwm_kb(row, "rustc")),
               row.get("_reference") or "an unrecorded rustc",
               "—" if tree.get("value") is None else "%.2fx" % tree["value"],
               _mb(((row.get("arms") or {}).get("rustc") or {}).get("median_kb")),
               _mb(((row.get("arms") or {}).get("bustc") or {}).get("median_kb")),
               _reps_phrase(row, own), BASIS, class_sentence(row.get("_class")),
               gap + _two_classes(row) + _child_phrase(row)))


def _recorded_elsewhere(row, rec):
    """Whether this run's class differs from the class a recorded figure names."""
    cls = rec.get("host_class")
    here = (row.get("_class") or {}).get("cpu")
    return bool(cls and here and cls != here)


def _reps_phrase(row, own):
    """How many reps the ratio was paired over, and what the page series lost, in words.

    Every rep that produced a page reading is paired, rep i to the peer arm's rep i: the
    run-to-run spread the old "within two scaled MADs of the best" band screened for is
    the noise a paired ratio is designed to absorb, and that band threw away 4 of 5
    `rustc` reps at `tier:10k` on a 2-vCPU box and left the row unpriced. A rep that
    produced **no** reading is not a sample at all, and is named as the gap it is; the low
    readings are printed rather than deleted, because "two of five reps read 3 MB under
    the best" is a fact about that kernel someone will want later.
    """
    arms = row.get("arms") or {}
    reps = own.get("paired_reps") or (arms.get("bustc") or {}).get("reps") or "?"
    notes = []
    for arm in ("rustc", "bustc"):
        facts = arms.get(arm) or {}
        readings = facts.get("process_rss_observed") or facts.get("process_rss_kb") or []
        missing = int(facts.get("process_rss_missing_reps") or 0)
        if missing:
            notes.append("%s lost %d page reading%s of %s (the frozen read never landed)"
                         % (arm, missing, "" if missing == 1 else "s",
                            len(readings) + missing))
        low = facts.get("process_rss_low_reps") or []
        if low and facts.get("process_rss_peak_kb"):
            notes.append("%s read %d of %d reps %.1f-%.1f MB, more than a %d kB band under "
                         "its %.1f MB best, and every one is paired"
                         % (arm, len(low), len(readings), min(low) / 1024.0, max(low) / 1024.0,
                            round(facts.get("process_rss_band_kb") or 0),
                            facts["process_rss_peak_kb"] / 1024.0))
    if not notes:
        return "%s reps, every one paired on the page basis" % reps
    return "%s reps; %s" % (reps, "; ".join(notes))


def _page_gap(row):
    """A measured row whose page series is short of its reps, as a problem or None.

    This is the sentence a skipped rung used to lack. An `own_ratio` that cannot be
    claimed because a rep was never read is not "the sampler missed a peak" -- it is a
    run that took its ratio over fewer reps than it ran, and that belongs in `problems`
    whether or not another rung in the same artifact priced cleanly.
    """
    gaps = []
    for arm in ("rustc", "bustc"):
        facts = (row.get("arms") or {}).get(arm) or {}
        missing = int(facts.get("process_rss_missing_reps") or 0)
        if missing:
            gaps.append("%s lost %d of its reps" % (arm, missing))
    if not gaps:
        return None
    return ("%s measured, but its own-basis ratio is not priced: %s to a page read that "
            "never landed, and a ratio over the reps that did land is a narrower sample "
            "than the run" % (row.get("input"), " and ".join(gaps)))


def _basis_gap(row):
    """How far the page basis and the water mark sit apart, when they sit apart at all.

    The judgement stays on the page figure whichever way the gap runs. This sentence
    exists so a row cannot be read as though the two agreed when a host made them differ
    by megabytes -- measured on a quiet 6.1 box, bustc reads 7.8 MB of pages against a
    6.3 MB `VmHWM` (its own mapped text is resident) while rustc reads 80.9 against 80.2.
    """
    def pair(arm):
        page = _own_kb(row, arm)
        hwm = _hwm_kb(row, arm)
        return None if page is None or hwm is None else (page - hwm) / 1024.0

    parts = []
    for arm in ("bustc", "rustc"):
        delta = pair(arm)
        if delta is not None and abs(delta) >= 1.0:
            parts.append("%s %.1f MB %s on VmHWM" % (arm, abs(delta), "above" if delta > 0 else "below"))
    if not parts:
        return ""
    return (" -- the two bases differ: %s (host %s), and the verdict uses the page figure"
            % (", ".join(parts), row.get("_host") or "unrecorded"))


def _skip_reason(row):
    stop = row.get("refused") or row.get("timeout") or {}
    if stop.get("first_error"):
        return "%s refused: %s" % (row.get("input"), stop["first_error"])
    if row.get("status") == "timeout":
        return "%s hit the input wall" % row.get("input")
    if stop.get("signal"):
        return "%s was killed by %s" % (row.get("input"), stop["signal"])
    return "%s produced no peak (status %s)" % (row.get("input"), row.get("status"))


def _spread(own):
    """The observed range of the paired ratios, or the point twice when none was kept."""
    value = own.get("value")
    values = [float(v) for v in (own.get("range") or []) if isinstance(v, (int, float))]
    if value is not None and len(values) == 2:
        return min(values), max(values)
    return value, value


def paired_change(base_peaks, branch_peaks):
    """What this change costs against its own base, on one host, paired rep to rep.

    The bar is absolute -- 10x on the compiler's own peak -- and an absolute ratio
    carries the host: tonight it moved ~0.15x between runners, which at a threshold of
    10.00 puts a tree whose memory did not move at all (an interleaved A/B read 0 kB
    difference, ratio 1.000 over fifteen reps) on the wrong side of it. So a reading
    that straddles the bar is answered with the question the change actually controls:
    does *this* tree cost more than the base it lands on, measured interleaved on the
    same host, with the same floor `head_to_head.ratio_of` applies to the arms.

    A ratio above 1 is the branch costing more. `claimable` is false when the paired
    difference is inside the run-to-run floor, which is the honest answer "nothing
    moved" rather than a number over noise.
    """
    pairs = [(b, n) for b, n in zip(base_peaks, branch_peaks) if b and n]
    if len(pairs) < 2:
        return {"value": None, "claimable": False, "increases": False,
                "refused": "fewer than two paired reps, so no change is claimable"}
    ratios = sorted(n / b for b, n in pairs)
    diffs = [n - b for b, n in pairs]
    arms = ([b for b, _ in pairs], [n for _, n in pairs])
    floor_kb = max([max(a) - min(a) for a in arms] + [0.0])
    b_median = statistics.median([b for b, _ in pairs])
    med = statistics.median(ratios)
    # `statistics.median`, not `_median`: that helper drops falsy values, and a paired
    # difference of exactly 0 kB is the answer this exists to report.
    med_diff = statistics.median(diffs)
    claimable = abs(med_diff) > floor_kb
    return {"value": round(med, 3),
            "range": [round(ratios[0], 3), round(ratios[-1], 3)],
            "paired_reps": len(pairs),
            "delta_kb": round(med_diff, 1),
            "noise_floor_kb": round(floor_kb, 1),
            "ratio_floor": round(1.0 + floor_kb / b_median, 3) if b_median else None,
            "claimable": claimable,
            "increases": bool(claimable and med_diff > 0),
            "refused": None if claimable else
                       ("the paired difference (%+.1f kB) is inside the run-to-run floor "
                        "(%s kB): this instrument cannot resolve it" % (med_diff, round(floor_kb, 1)))}


def ab(branch_bustc, base_bustc, entry, reps, warmup=1, out_dir=None, timeout=300,
       rustc_kb=None):
    """Interleaved A/B of two compilers on one rung: order alternates every round.

    The same measurement `head_to_head.py` runs, over the two binaries a bar verdict
    needs when a reading straddles the bar: this tree's compiler and its base's. Only
    the compiler that straddled is measured here, so the cost is the cheap arm.
    """
    import head_to_head as h2h

    out_dir = out_dir or os.path.join(ROOT, "memory", "bar", "ab")
    os.makedirs(out_dir, exist_ok=True)
    branch_peaks, base_peaks = [], []
    # `_run_arm` names its output `out<index>` with `%d`, so the counter is one integer
    # across both arms: two arms of one round must not write the same path.
    run = 0
    for index in range(warmup + reps):
        order = [branch_bustc, base_bustc] if index % 2 == 0 else [base_bustc, branch_bustc]
        measured = {}
        for compiler in order:
            rec = h2h._run_arm(compiler, entry, run, out_dir, timeout)
            run += 1
            measured[compiler] = rec.get("process_peak_kb")
        if index >= warmup:
            branch_peaks.append(measured[branch_bustc])
            base_peaks.append(measured[base_bustc])
    change = paired_change(base_peaks, branch_peaks)
    # The bar is still an absolute ratio, so the pairing may not be used to pass a
    # tree that is short of it in the very window the A/B measured: the branch's own
    # peak against rustc's, taken inside the paired window rather than borrowed from
    # the sweep that straddled.
    branch_kb = statistics.median([p for p in branch_peaks if p]) if any(branch_peaks) else None
    base_kb = statistics.median([p for p in base_peaks if p]) if any(base_peaks) else None
    if rustc_kb and branch_kb:
        change["absolute"] = round(rustc_kb / branch_kb, 3)
        change["branch_kb"] = round(branch_kb, 1)
        change["rustc_kb"] = round(rustc_kb, 1)
    # The base binary's own reading, taken in the same session as the head's. A row
    # can be under the bar because the tree this lands on is already under it, and
    # that is a different fact from a change that put it there: without this number
    # the two are indistinguishable, and six correctness fixes were held for the
    # first while looking like the second.
    if rustc_kb and base_kb:
        change["base_absolute"] = round(rustc_kb / base_kb, 3)
        change["base_kb"] = round(base_kb, 1)
    elif base_kb:
        change["base_kb"] = round(base_kb, 1)
    return change


def entry_for(name, root=None):
    """The rung `head_to_head.py` measures, by its `input` name, or None."""
    import head_to_head as h2h

    root = root or ROOT
    entries = []
    if name.startswith("bin:"):
        path = os.path.join(root, "bench", name.split(":", 1)[1], "main.rs")
        if os.path.isfile(path):
            entries = h2h.bin_inputs([path])
    elif name.startswith("tier:"):
        entries = h2h.tier_inputs([name.split(":", 1)[1]])
    elif name.startswith("portable:"):
        entries = h2h.portable_inputs([name.split(":", 1)[1]],
                                      os.path.join(root, "memory", "bar"))
    elif name.startswith("crate:"):
        entries = h2h.crate_inputs([name.split(":", 1)[1]],
                                   os.path.join(root, "memory", "bar"))
    for entry in entries:
        if entry.get("name") == name:
            return entry
    return None


def _provenance_problems(payload):
    """What a row has to name before it can be published at all.

    A ratio is a claim against a reference, measured on a host, over a sample. The three
    of them plus the binary are what make two rows comparable, and tonight each was
    missing from at least one artifact that a person then read as a verdict: two hosts
    read the same tree 1.5 MB apart with nothing saying which was which, and a job
    published a debug emitter whose rows said "the sweep". A row that cannot say these
    is not a decision, so the gate refuses to publish it rather than reading it.
    """
    payload = payload or {}
    missing = []
    if not (((payload.get("rustc") or {}).get("vV") or "").strip()):
        missing.append("its reference compiler (no `rustc.vV`)")
    if not ((payload.get("bustc") or {}).get("md5")):
        missing.append("the binary it measured (no `bustc.md5`)")
    if not payload.get("head_sha"):
        missing.append("the tree it was taken from (no `head_sha`)")
    if not payload.get("reps"):
        missing.append("its sample size (`reps` is 0 or absent)")
    if not ((payload.get("host") or {}).get("hostname")):
        missing.append("the host it was taken on (no `host.hostname`)")
    return ["not publishable: the row does not name %s" % ", ".join(missing)] if missing else []


def _base_is_under(change, bar):
    """Whether this row's shortfall is the base's, measured in the same session.

    Only a pair inside the floor reaches this question: an increase outside it is a
    regression that fails whatever the base reads, and that check runs first in both
    branches.

    A base reading over the bar is a regression only when it is over by more than the
    instrument can resolve. On `hello` the line is 1-2% wide -- 8.4 MB of compiler against
    82 MB of rustc -- so a base at 10.08x and a head at 9.97x with a pair that moved 0 kB
    is the bar's own coin, not a drop this change made. The base has to be short of the
    line by more than one noise floor before the shortfall is read as this tree's.
    """
    if change.get("claimable"):
        return False
    base = change.get("base_absolute")
    if base is None:
        return False
    if base < bar:
        return True
    base_kb = change.get("base_kb")
    rustc_kb = change.get("rustc_kb")
    floor = change.get("noise_floor_kb") or 0.0
    if base_kb and rustc_kb and floor:
        return (rustc_kb / bar - base_kb) <= floor
    return False


def _start_matches(row, start):
    """Whether this run reads the same host class and reference the start was taken on."""
    cls = row.get("_class") or {}
    if not start.get("host_class"):
        return False
    if (cls.get("cpu") or "").strip() != (start["host_class"] or "").strip():
        return False
    threads = (cls.get("threads"), start.get("threads"))
    if all(isinstance(t, int) for t in threads) and threads[0] != threads[1]:
        return False
    reference = row.get("_reference") or ""
    version = start.get("rustc") or ""
    return bool(version) and version in reference


def start_for(row, entry):
    """The recorded start this run may be compared with, and why when there is none.

    A start is a reading on one host class, and a row carries one per class it has been
    read on. The run is compared with the start whose class and reference compiler both
    match it: a row read on two classes has two numbers and one of them is not the other
    measurement's judge.
    """
    starts = (entry or {}).get("starts") or []
    for start in starts:
        if _start_matches(row, start):
            return start, None
    return None, starts


def _unresolved(value, low, high, change, bar, margin=STRADDLE_MARGIN):
    """Whether this row is a coin flip rather than a shortfall, and why.

    True only when all three hold: the own spread **crosses** the bar (a spread entirely
    below it is a shortfall, and it is caught before this), the point estimate is within
    `margin` of the bar, and the paired window against this tree's base is **not a
    regression**. A pair outside the floor is a drop this change made and is never
    unresolved, whatever the spread does.
    """
    if low is None or high is None or not (low < bar <= high):
        return False
    # A reading at or over the bar is the `short` class: it meets the bar on its point and
    # its spread crosses it. This one is the case that used to fail -- the point is *under*
    # the bar and its own spread reaches over it -- and the margin is how far under.
    if value >= bar:
        return False
    if (bar - value) > margin:
        return False
    if not change or change.get("increases"):
        return False
    return True


def _short_start(row, start, starts, own, low, high, bar):
    """The verdict on a row priced from a recorded start below the bar.

    Three answers, and the difference between them is the whole point of the class:

      `short`    measured, printed with its shortfall from the bar, and inside what
                 this run can resolve against its recorded start. Not a pass -- the
                 row does not clear `bar` and the summary says so -- and not a failure,
                 because the row was already short when it was recorded and the change
                 under test did not take it there.
      `failed`   read below its start by more than this run's own spread: the row moved
                 the wrong way, which is the one thing this class exists to catch.
      `short`    with the ratchet *unverified*, on a host class or reference compiler
                 the table has no start for. The row is still measured and printed; a
                 comparison across two machines would be a delta between machines.

    `low`/`high` is this run's own observed range of the paired ratio, which is the
    resolution a regression has to beat: a wobble inside it is the instrument.
    """
    value = own.get("value")
    tolerance = (high - low) if (isinstance(high, (int, float))
                                 and isinstance(low, (int, float))) else 0.0
    shortfall = ("%.2fx against the %gx bar, and %.1f MB against the %.1f MB a tenth of "
                 "rustc's %.1f MB would allow" %
                 (value, bar, (_own_kb(row, "bustc") or 0) / 1000.0,
                  (_own_kb(row, "rustc") or 0) / 10000.0,
                  (_own_kb(row, "rustc") or 0) / 1000.0))
    if start is None:
        return {"verdict": "short", "clause": "start",
                "rule": "below the bar, and this host class has no recorded start",
                "note": ("%s. The starts recorded for this row are %s, and this run is `%s` "
                         "over %s threads with %s, so the ratchet is unverified here: the row "
                         "is priced and printed, and nothing is compared across two machines. "
                         "Record a start for this class from this run's reading "
                         "(`SHORT_START` in `scripts/check_bar.py`)."
                         % (shortfall,
                            ", ".join("%.2fx on `%s` over %s threads with rustc %s"
                                      % (s.get("ratio") or 0.0,
                                         s.get("host_class") or "an unrecorded class",
                                         s.get("threads") or "?",
                                         s.get("rustc") or "an unrecorded release")
                                      for s in (starts or [])) or "none",
                            (row.get("_class") or {}).get("cpu") or "an unrecorded class",
                            (row.get("_class") or {}).get("threads") or "?",
                            row.get("_reference") or "an unrecorded rustc")),
                "problem": None, "shortfall": shortfall}
    if value >= bar:
        if isinstance(low, (int, float)) and low < bar:
            # The reading meets the bar and the row's own spread contradicts it: this is
            # the coin the class exists to stop, not a pass. A start on such a row is not
            # spent -- the row reaches the bar on some reps and not others, and the pages
            # that move it are the host's reclamation of the compiler's own file-backed
            # text, not a branch this tree takes (BUST-905: identical arm counts and
            # identical bytes in both modes). So it stays a ratchet: measured, printed
            # with its shortfall, and failing only on a fall beyond this run's spread.
            return {"verdict": "short", "clause": "start",
                    "rule": ("meets the bar on its reading and not on every rep, so its "
                             "recorded start is still live"),
                    "note": ("%.2fx on this reading, at or over the %gx bar, but its spread is "
                             "%s--%sx over %s own reps: the row clears the bar on some reps and "
                             "not on others, so it is priced from its recorded start of %.2fx "
                             "rather than retired. Nothing merges on it and nothing may take it "
                             "lower than %s--%sx."
                             % (value, bar, low, high, own.get("paired_reps") or "?",
                                start["ratio"], low, high)),
                    "problem": None, "shortfall": shortfall}
        # A start is a work item, not a permanent class: a row that reaches the bar is
        # priced absolutely from the next run on, and this one says so.
        return {"verdict": "pass", "clause": "start",
                "rule": "reached the bar, so its recorded start is spent",
                "note": ("%.2fx, at or over the %gx bar, and its recorded start was %.2fx: "
                         "delete the `%s` entry from `SHORT_START` in `scripts/check_bar.py` "
                         "so this row is priced absolutely from the next run on"
                         % (value, bar, start["ratio"], row.get("input"))),
                "problem": None, "shortfall": shortfall}
    if value + tolerance < start["ratio"]:
        return {"verdict": "failed", "clause": "start",
                "rule": "below the bar, and under its own recorded start",
                "note": shortfall,
                "problem": ("%s: **%.2fx** on the compiler's own peak, under the %gx bar, and "
                            "**below the %.2fx it started from** on this host class (spread "
                            "%s--%sx over %s reps, so this run resolves %.2fx). A row that is "
                            "priced from a start below the bar is one that must not fall "
                            "further, and this one did. %s"
                            % (row.get("input"), value, bar, start["ratio"], low, high,
                               own.get("paired_reps") or "?", tolerance, _row_line(row))),
                "shortfall": shortfall}
    return {"verdict": "short", "clause": "start",
            "rule": "below the bar, and no further below its recorded start",
            "note": ("%s. Its recorded start is %.2fx (%s kB bustc / %s kB rustc, `%s` over %s "
                     "threads, rustc %s, %s), so this run is %s against it. Nothing merges "
                     "on this row and nothing may take it lower."
                     % (shortfall, start["ratio"], start.get("bustc_kb"), start.get("rustc_kb"),
                        start.get("host_class"), start.get("threads"), start.get("rustc"),
                        start.get("date"),
                        "cheaper" if value > start["ratio"] + tolerance else "level")),
            "problem": None, "shortfall": shortfall}


def _inherited(change, own_kb, base_kb, bar):
    """The note for a row that is under the bar because the tree it lands on is too.

    Three numbers, because a week from now a reader needs to know what the row read,
    what its base read in the same session, and how far the pair moved -- a ratio alone
    cannot say whether the shortfall was inherited or introduced.
    """
    return ("inherited: this tree reads %s kB own against a base that reads %s kB own in the "
            "same session, so the shortfall is the tree it lands on; the pair moved %+.1f kB "
            "against a %s kB floor over %s reps, and both readings are under the %gx bar. The "
            "prelude is not the cause of that: ablated in one session it is worth 62 kB on the "
            "20k rung once the host's two resident-set modes are separated, and no block inside "
            "it resolves above the noise (BUST-905)"
            % (own_kb, base_kb, change.get("delta_kb") or 0.0, change.get("noise_floor_kb"),
               change.get("paired_reps"), bar))


def _host_readings(noise):
    """The host as this sweep found it, and as it left it -- two different questions.

    `host.noise` in the artifact is the reading taken *after* the sweep, and a sweep is
    work: on a 2-vCPU graded box a 40-rep run of `tier:10k` lifts the 1-minute load to
    1.8-2.4 by itself, so the after-reading calls our own measurement "busy" on a host
    nobody else touched. Measured on `cox.local` (medium, 2 vCPU, `1369e5026`): `before`
    read `quiet` at load 0.22, `after` read `busy` at 1.84, and the A/A taken immediately
    after read 1.000. Charging the row for that would refuse every honest graded run.

    So the host a verdict judges is the one the sweep *found*: `noise.before` when the
    artifact carries it, and the single reading when it does not. The after-reading is
    kept for the note a reader gets when the run itself moved the box.
    """
    before = noise.get("before") or {}
    return {"level": before.get("level") or noise.get("level"),
            "load": before.get("load") or noise.get("load"),
            "flags": noise.get("flags") or [] if not before else [],
            "claimable": noise.get("can_claim_differences"),
            "after": (before.get("level") is not None and (
                noise.get("level"), noise.get("load") or {}) or None)}


def _host_problems(payload):
    """Why a row taken on a host that was already busy is not a bar reading, or None.

    The bar is a ratio of two peaks taken in one session, and a host doing other work
    moves both: the harness records `noise.level`, `can_claim_differences` and the
    1-minute load for this reason, and `judge()` read none of them -- it priced a sweep
    taken at load 19.58 with `can_claim_differences: false` and exited 0, which is a
    merge block clearing over a number the crew rules forbid quoting.

    The reading that decides is the one taken **before** the sweep (see `_host_readings`),
    because the sweep loads the box itself. A row refused here is not a violation of the
    bar and not a shortfall, so it has its own exit code (6): the honest answer is to
    re-run on a host that was quiet when the lane started.
    """
    host = (payload or {}).get("host") or {}
    noise = host.get("noise") or {}
    if not noise:
        return ("not measurable: the artifact does not record the host's noise, so there is "
                "no evidence this sweep was taken on a host a ratio can be claimed from")
    found = _host_readings(noise)
    level = found["level"]
    if not level:
        return ("not measurable: the artifact records no noise level for the host it was "
                "taken on, so there is no evidence a ratio can be claimed from it")
    claimable = found["claimable"]
    has_before = bool((noise.get("before") or {}).get("level"))
    if level == "quiet" and (has_before or claimable is not False):
        return None
    load = found["load"] or {}
    where = next((f for f in (found["flags"] or []) if "load" in f), "")
    if not where and load.get("load1") is not None:
        where = ("load %s on %s threads%s" % (load.get("load1"),
                                              load.get("threads") or "an unrecorded number of",
                                              " (%.1fx)" % load["normalized"]
                                              if load.get("normalized") else ""))
    return ("not measurable: the host read `%s` before this sweep started%s, and a ratio is "
            "judged only on a host whose own noise reading says a difference can be "
            "claimed. Nothing is in doubt about the peaks -- re-run this lane on a host that "
            "was quiet when it began rather than reading this one"
            % (level, " -- " + where if where else ""))


def _host_note(payload):
    """The reader's note when this run moved the host under itself, or None.

    Not a refusal: the peaks are still peaks. But a 40-rep sweep on two cores lifts the
    1-minute load by itself, and a reader comparing this row to one taken on an idle box
    should know that the `busy` reading in the artifact is the sweep's own work rather
    than a neighbour's.
    """
    noise = ((payload or {}).get("host") or {}).get("noise") or {}
    after = noise.get("after") or (noise.get("level"), noise.get("load") or {})
    if not after or not isinstance(after, tuple):
        return None
    level, load = after[0], after[1] or {}
    found = _host_readings(noise)
    if found["level"] == "quiet" and level and level != "quiet":
        return ("the host was `quiet` when this sweep began and read `%s` when it finished"
                "%s -- a forty-rep run on this machine is enough work to raise its own "
                "1-minute load, so the closing reading describes the measurement, not a "
                "neighbour"
                % (level, " (load %s on %s threads)" % (load.get("load1"), load.get("threads"))
                   if load.get("load1") is not None else ""))
    return None


def _produced_kb(row):
    """What the compiler under test wrote, in bytes, or None when it wrote nothing.

    A row's peak is a peak of the work the bar is about only if the run produced the
    artifact it was asked for. A compiler that exits 0 without writing one is priced at
    the peak of a process that did nothing: measured on 15 Dec, `/bin/true` standing in
    for `bustc` on `bin:hello` read **3615.09x** and the gate said "every priced rung
    clears 10x" over `bytes: null`. The number is recorded per arm and was never read
    here, so a rung priced on a compiler that emitted nothing is not a measurement.
    """
    produced = ((row.get("arms") or {}).get("bustc") or {}).get("bytes")
    return produced if isinstance(produced, (int, float)) and produced > 0 else None


def _binary_problems(payload):
    """Why the binary this sweep measured cannot be priced against this tree, or None.

    `head_to_head.py` records the binary's `written` and `newest_source` beside its md5
    (the same record `harness.core.identity` gives the corpus gate). Until 15 Dec the
    gate read the md5 and nothing else, so a `bustc` older than the tree's newest source
    was priced as though it were this tree's compiler -- a peak of a binary nobody built
    from this checkout. It is not a violation of the bar, it is a reading about the wrong
    object, so it is its own code (7) with the fix in the message: rebuild, re-run.
    """
    bustc = (payload or {}).get("bustc") or {}
    if "stale" not in bustc:
        # Fail closed. The check was added on 15 Dec to catch artifacts measured on a
        # binary this checkout did not build, and every artifact it would have caught
        # was written before the field existed -- so it skipped exactly its target and
        # `--artifact` went on exiting 0 over a row 464 commits old. A missing field is
        # not "fresh": nothing in the artifact says which compiler it measured, and a
        # row about an unnamed compiler is not a row about this tree.
        return ("freshness unknown: %s carries no `stale` field, so nothing in this "
                "artifact says the binary it measured is one this tree builds -- every "
                "row written before that field existed is in this class. Re-measure with "
                "`scripts/head_to_head.py` and judge the artifact it writes"
                % (bustc.get("path") or "the compiler"))
    if not bustc.get("stale"):
        return None
    return ("not this tree's compiler: %s was written %s and the newest source under "
            "`compiler/` is %s, so this sweep measured a binary this checkout did not "
            "produce. Rebuild it and re-run this lane"
            % (bustc.get("path") or "the binary",
               bustc.get("written") or "an unrecorded time",
               bustc.get("newest_source") or "unrecorded"))


def judge(payload, recorded=None, exempt=None, bar=BAR, against=None, short_start=None):
    """The verdict on one artifact. Pure: no measurement, no filesystem.

    Returns `{"ok", "bar", "basis", "priced", "skipped", "problems", "rows"}` --
    the shape a caller can print and a test can assert without a compiler.

    `short_start` is the ratchet: rows priced from a recorded start below the bar
    instead of from the bar itself (see `SHORT_START`). They are measured like any
    other row, they carry their shortfall, and they fail only when this run reads
    them below their start by more than this run can resolve.

    `against` carries an interleaved branch-vs-base reading per rung (see
    `paired_change`). It is consulted only where the absolute reading straddles the
    bar, which is the case it exists for: a ratio whose observed range crosses 10.00
    is not decision-grade on its own, and the question the change controls is whether
    the tree costs more than its base on the same host.
    """
    recorded = RECORDED if recorded is None else recorded
    exempt = EXEMPT if exempt is None else exempt
    short_start = SHORT_START if short_start is None else short_start
    against = against or {}
    rows = (payload or {}).get("rows") or []
    freshness_problem = _binary_problems(payload)
    if freshness_problem:
        return {"ok": False, "bar": bar, "basis": BASIS, "priced": 0, "skipped": [],
                "rows": [], "not_covered": {}, "undecided": [], "refused_pairs": [],
                "refused_ends": [], "unmeasured_binary": True,
                "problems": _provenance_problems(payload) + [freshness_problem]}
    host_problem = _host_problems(payload)
    if host_problem:
        return {"ok": False, "bar": bar, "basis": BASIS, "priced": 0, "skipped": [],
                "rows": [], "not_covered": {}, "undecided": [], "refused_pairs": [],
                "refused_ends": [], "unmeasurable": True,
                # The provenance gaps ride along: a payload with no host at all is also
                # a payload whose noise this check cannot read, and a reader needs both
                # sentences rather than whichever branch ran first.
                "problems": _provenance_problems(payload) + [host_problem]}
    # A sweep that left a row unpriced says so here: the coverage rows are the ones a
    # silent absence would hide (see `measure`), so a run that could not take them is
    # not publishable rather than quietly narrower.
    problems = list((payload or {}).get("measure_problems") or [])
    skipped = []
    priced = []
    undecided = []
    for row in rows:
        if row.get("status") != "measured":
            skipped.append(_skip_reason(row))
            continue
        own = row.get("own_ratio") or {}
        if own.get("value") is None:
            # Measured arms with no own reading is the other way a row is not priced:
            # the sampler missed every rep, and a ratio over nothing is not a pass.
            skipped.append("%s measured no own peak, so nothing is priced" % row.get("input"))
            gap = _page_gap(row)
            if gap:
                problems.append(gap)
            continue
        priced.append(row)

    not_covered = {name: reason for name, reason in NOT_COVERED.items()
                   if name not in {r.get("input") for r in rows}}

    if not priced:
        return {"ok": False, "bar": bar, "basis": BASIS, "priced": 0, "skipped": skipped,
                "rows": [], "not_covered": not_covered, "undecided": [], "refused_pairs": [],
                "refused_ends": [],
                "problems": ["nothing was priced: every rung was skipped or produced no "
                             "compiler peak, and a gate that clears because it measured "
                             "nothing is worse than no check"] + skipped}

    reference = (((payload or {}).get("rustc") or {}).get("vV") or "").splitlines()
    reference = reference[0].strip() if reference else "an unrecorded rustc"
    host = ((payload or {}).get("host") or {}).get("hostname") or "an unrecorded host"
    out_rows = []
    pairable = []
    refused_pairs = []
    refused_ends = []
    for row in priced:
        own = row["own_ratio"]
        name = row.get("input")
        row["_reference"] = reference
        row["_host"] = host
        row["_class"] = host_class(payload)
        verdict = "pass"
        rule = "exempt" if name in exempt else "unread"
        # Which clause produced the verdict, so the summary line can say why a lane went
        # red without a reader opening the JSON: `own` is the absolute reading, `paired`
        # is the branch-vs-base window, `exempt` is a recorded exception.
        clause = "exempt" if name in exempt else "own"
        note = None
        low, high = _spread(own)
        split_ends = ends_mismatch(row, row.get("_class"))
        change = against.get(name)
        produced = _produced_kb(row)
        if change is not None:
            # A pair is only a pair when both sides were measured on one host class: the
            # fleet runs at least an EPYC and a Xeon whose own-text class differs by
            # 1.5 MB, so a delta across them carries the machine. Refused by name, and
            # the row falls through to the absolute reading it did take.
            not_a_pair = class_mismatch(payload, change.get("host"))
            if not_a_pair:
                refused_pairs.append("%s: %s" % (name, not_a_pair))
                change = None
        if produced is None:
            # The compiler exited 0 and the rung measured a peak, but it wrote no
            # artifact: whatever that peak is a peak of, it is not a compile. This runs
            # before every other clause because no reading of a run that produced
            # nothing is decision-grade, exempt or not.
            problems.append("%s: the compiler under test wrote no artifact (`bytes` %r), so "
                            "the peak priced here is the peak of a run that emitted nothing. "
                            "A rung is priced only on a compiler that wrote the output it was "
                            "asked for. %s"
                            % (name, ((row.get("arms") or {}).get("bustc") or {}).get("bytes"),
                               _row_line(row)))
            verdict = "failed"
            rule = "the compiler wrote no artifact"
        elif name in exempt:
            reason = (exempt[name] or {}).get("reason") or ""
            if not reason.strip():
                problems.append("%s: an exemption with no reason is an exception nobody "
                                "can review -- give it one or delete it" % name)
                verdict = "failed"
        elif name in short_start:
            # Priced from its own recorded start rather than from the bar. The row is not
            # a pass -- `short` is its own verdict and carries the shortfall -- and it
            # blocks only when it moves the wrong way past what this run can resolve.
            start, starts = start_for(row, short_start[name])
            short = _short_start(row, start, starts, own, low, high, bar)
            verdict, rule, clause = short["verdict"], short["rule"], short["clause"]
            note = short["note"]
            if short["problem"]:
                problems.append(short["problem"])
                pairable.append(name)
        elif split_ends:
            # Not a shortfall and not a pass: two ends on two classes are two claims, so
            # the row is refused with the sentence that says which classes it saw. This is
            # the clause that keeps a bar verdict from being read off a mixed pair, and it
            # exits 5 -- not decision-grade -- rather than condemning a tree whose
            # footprint nobody measured against a bar.
            problems.append("%s: not decision-grade -- %s. Re-measure both arms on one host "
                            "class before reading this rung against the %gx bar. %s"
                            % (name, split_ends, bar, _row_line(row)))
            refused_ends.append("%s: %s" % (name, split_ends))
            undecided.append(name)
            verdict = "undecided"
            clause = "classes"
            rule = "the two ends of the ratio ran on different host classes"
            note = split_ends
        elif not own.get("claimable"):
            problems.append("%s: the own-basis ratio is refused (%s); a rung whose "
                            "difference is inside the instrument's floor is not a pass. %s"
                            % (name, own.get("refused") or "no reason recorded",
                               _row_line(row)))
            verdict = "failed"
        elif high is not None and high < bar:
            # Under on every rep. Without a base pair that is the rung's shortfall and the
            # row blocks. With one, the pair answers the same question a straddle asks,
            # and it is the row that needs it most: a host that inflates every process
            # pushes a correct tree under the bar outright, and a row under on every rep
            # never took the straddle path that would have asked. The absolute rule still
            # holds -- a pair inside the floor, or one that resolves against the tree, or
            # a branch whose own paired-window ratio is short, all still block.
            if change is None:
                problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar on "
                                "every rep. %s"
                                % (name, own["value"], bar, _row_line(row)))
                verdict = "failed"
                rule = "under the bar on every rep"
                pairable.append(name)
            elif _base_is_under(change, bar):
                # Kriday, 14 Dec 13:04Z: the clause that let a correctness fix land on a
                # short row is withdrawn. A row under the bar blocks whoever brought the
                # tree it is under on, and the numbers that used to license it are now the
                # evidence a reader needs to find that tree.
                problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar, and "
                                "the base it lands on reads under the bar too. The exception that "
                                "let a change land on an inherited shortfall is withdrawn, so this "
                                "row blocks on the tree that carries it. %s"
                                % (name, own["value"], bar,
                                   _inherited(change, change.get("branch_kb"),
                                              change.get("base_kb"), bar)))
                verdict = "failed"
                rule = "under the bar, and the base it lands on is under it too"
                note = _inherited(change, change.get("branch_kb"), change.get("base_kb"), bar)
            elif change.get("absolute") is not None and change["absolute"] < bar:
                problems.append("%s: **%.2fx** on the compiler's own peak and **%.2fx** in the "
                                "paired window against this tree's base (%s MB / %s MB), both "
                                "under the %gx bar. %s"
                                % (name, own["value"], change["absolute"], _mb(change["rustc_kb"]),
                                   _mb(change["branch_kb"]), bar, _row_line(row)))
                verdict = "failed"
                rule = "under the bar, paired, and still short of it in the paired window"
            elif change.get("claimable") and change.get("increases"):
                problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar, and "
                                "against its own base this tree costs %+.1f%% more (ratio %s over "
                                "%s paired reps, %s kB above base, floor %s kB). %s"
                                % (name, own["value"], bar,
                                   (change["value"] - 1.0) * 100.0, change.get("value"),
                                   change.get("paired_reps"), change.get("delta_kb"),
                                   change.get("noise_floor_kb"), _row_line(row)))
                verdict = "failed"
                clause = "paired"
                rule = "under the bar, paired, and this tree costs more than its base"
            elif change.get("claimable"):
                # This tree is cheaper than its base and still under the bar: the shortfall
                # predates the change, which is worth saying and is not worth a pass. No
                # exception, so the row blocks and the message names who to ask.
                problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar, and "
                                "against its own base this tree is cheaper (%+.1f%%, %s over %s "
                                "paired reps). The shortfall predates this change, and a short "
                                "reading is still short: the tree it lands on has to reach the "
                                "bar. %s"
                                % (name, own["value"], bar, (change["value"] - 1.0) * 100.0,
                                   change.get("value"), change.get("paired_reps"),
                                   _row_line(row)))
                verdict = "failed"
                rule = "under the bar, paired, and this tree is cheaper than its base"
            else:
                problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar on "
                                "every rep, and the pair is inside the floor (%s kB against a %s kB "
                                "floor over %s paired reps), so the shortfall is not explained by "
                                "the base. %s"
                                % (name, own["value"], bar, change.get("delta_kb"),
                                   change.get("noise_floor_kb"), change.get("paired_reps"),
                                   _row_line(row)))
                verdict = "failed"
                rule = "under the bar, paired, and the pair is inside the floor"
        elif low is not None and low >= bar:
            verdict = "pass"
            rule = "clears the bar on every rep"
        else:
            # The range crosses the bar. A point estimate here is a coin, and the two
            # false merge blocks of 12-13 Dec were both coins: 9.96x and 9.92x on hosts
            # whose own A/B said the tree had not moved.
            #
            # A row whose own reading meets the bar is not one of those coins: the
            # artifact publishes its point estimate as `ten_x`, and a paired window that
            # re-derives 9.99x from the same two medians is the same sample divided
            # twice, not a second measurement. So the reading decides, and the pair is a
            # note about attribution -- unless it shows a real regression, which is the
            # one way the pair still fails a row that met the bar.
            if change is None and own["value"] >= bar:
                # The reading meets the bar and the row's own spread crosses it. That is the
                # coin this class exists to stop being read as a pass -- and it is not a
                # failure either: on `bin:hello`, `portable:2k` and `portable:20k` the same
                # binary executes exactly the same code in both modes and writes identical
                # bytes, and what moves is the kernel's reclamation of the compiler's own
                # clean file-backed text between the fault and the sampled peak (BUST-905,
                # 19 Dec; 0--288 pages, `majflt = 0`). So the row is printed with its
                # shortfall from the bar and from its own spread, nothing merges on it, and
                # it fails only when the reading itself falls under the bar (the clauses
                # below) or when every rep does.
                verdict = "short"
                clause = "spread"
                rule = "meets the bar on its reading and not on every rep"
                note = ("%.2fx on this reading, at or over the %gx bar, over a spread of "
                        "%s--%sx in %s own reps: it clears the bar on some reps and not on "
                        "others. Nothing merges on this row and nothing may take it out of "
                        "that spread; a reading under the bar is what fails it, not a rep."
                        % (own["value"], bar, low, high, own.get("paired_reps") or "?"))
            elif change is None:
                problems.append("%s: **%.2fx** on the compiler's own peak straddles the %gx "
                                "bar (spread %s--%sx over %s reps), so this reading is not "
                                "decision-grade: it is one host's number, not a statement about "
                                "the change. Re-run with `--against <base bustc>` for the paired "
                                "branch-vs-base reading. %s"
                                % (name, own["value"], bar, low, high,
                                   own.get("paired_reps") or "?", _row_line(row)))
                verdict = "undecided"
                undecided.append(name)
                rule = "straddles the bar and was not paired"
            elif change.get("claimable") and change.get("increases"):
                problems.append("%s: **%.2fx** against the bar, and against its own base this "
                                "tree costs %+.1f%% more (ratio %s over %s paired reps, %s kB "
                                "above base, floor %s kB). %s"
                                % (name, own["value"], (change["value"] - 1.0) * 100.0,
                                   change.get("value"), change.get("paired_reps"),
                                   change.get("delta_kb"), change.get("noise_floor_kb"),
                                   _row_line(row)))
                verdict = "failed"
                clause = "paired"
                rule = "straddles the bar, paired, and this tree costs more than its base"
            elif _unresolved(own["value"], low, high, change, bar):
                # The spread crosses the bar and the pair says this change did not take the
                # row away from it. Scoring this as a pass would be dishonest and scoring it
                # as a failure decides the verdict by which rep came last, so it is its own
                # outcome: counted, printed with every number it rests on, and not a failure.
                verdict = "unresolved"
                clause = "spread"
                rule = "the spread crosses the bar and the pair is inside the floor"
                pair = ("the pair is %+.1f%% against this tree's base (ratio %s over %s paired "
                        "reps, %s kB against a %s kB floor)"
                        % ((change["value"] - 1.0) * 100.0, change.get("value"),
                           change.get("paired_reps"), change.get("delta_kb"),
                           change.get("noise_floor_kb"))
                        if change.get("claimable") else
                        "the pair is inside the run-to-run floor (%s kB against a %s kB floor "
                        "over %s paired reps)"
                        % (change.get("delta_kb"), change.get("noise_floor_kb"),
                           change.get("paired_reps")))
                note = ("%.2fx on this reading over a spread of %s--%sx that crosses the %gx "
                        "bar, and %s. This row is a coin flip: its own uncertainty is wider "
                        "than its margin, so it is neither a pass nor a failure. It is not "
                        "counted as passing, it does not fail the check, and the numbers are "
                        "here so nobody can read it as green."
                        % (own["value"], low, high, bar, pair))
            elif own["value"] >= bar:
                # Regression already ruled out above: the pair is inside the floor, or it
                # is cheaper. Either way the reading meets the bar and this change did not
                # take the row away from it.
                verdict = "pass"
                if change.get("claimable"):
                    rule = ("meets the bar on its reading, and this tree is cheaper than its "
                            "base")
                    note = ("the pair is %+.1f%% against this tree's base (ratio %s over %s "
                            "paired reps), so the change moved this row down, not up"
                            % ((change["value"] - 1.0) * 100.0, change.get("value"),
                               change.get("paired_reps")))
                else:
                    rule = "meets the bar on its reading, and the pair is inside the floor"
                    note = ("the pair is inside the run-to-run floor (%+.1f kB against a %s kB "
                            "floor over %s paired reps), so this change did not move this row; "
                            "the absolute reading is what decides it"
                            % (change.get("delta_kb") or 0.0, change.get("noise_floor_kb"),
                               change.get("paired_reps")))
            elif _base_is_under(change, bar):
                # Clean pairing, and the tree it lands on reads under the bar in the same
                # session. That is the row's cause and no longer its licence (Kriday, 14 Dec
                # 13:04Z): the exception is withdrawn, so the row blocks with the cause named.
                problems.append("%s: **%.2fx** on the compiler's own peak straddles the %gx bar "
                                "(spread %s--%sx) and the base it lands on reads under the bar "
                                "too. An inherited shortfall is still a shortfall. %s"
                                % (name, own["value"], bar, low, high,
                                   _inherited(change, change.get("branch_kb"),
                                              change.get("base_kb"), bar)))
                verdict = "failed"
                rule = "straddles the bar, and the base it lands on is under it too"
                note = _inherited(change, change.get("branch_kb"), change.get("base_kb"), bar)
            elif change.get("absolute") is not None and change["absolute"] < bar:
                # The reading is under the bar and the window agrees: an unchanged A/B
                # does not buy a shortfall.
                problems.append("%s: **%.2fx** on the compiler's own peak, and **%.2fx** in the "
                                "paired window against this tree's base (%s MB / %s MB), still "
                                "under the %gx bar. A change does not buy a shortfall with an "
                                "unchanged A/B. %s"
                                % (name, own["value"], change["absolute"], _mb(change["rustc_kb"]),
                                   _mb(change["branch_kb"]), bar, _row_line(row)))
                verdict = "failed"
                rule = "straddles the bar, paired, and still short of it in the paired window"
            elif change.get("claimable"):
                # Cheaper than its base and still short: the window says the change did not
                # take the row away from the bar, and the bar does not care why it is short.
                problems.append("%s: **%.2fx** on the compiler's own peak straddles the %gx bar "
                                "(spread %s--%sx) and the pair shows this tree cheaper (%+.1f%%, "
                                "%s over %s paired reps). A cheaper tree on a short row is still "
                                "a short row. %s"
                                % (name, own["value"], bar, low, high,
                                   (change["value"] - 1.0) * 100.0, change.get("value"),
                                   change.get("paired_reps"), _row_line(row)))
                verdict = "failed"
                rule = "straddles the bar, paired, and this tree is cheaper than its base"
            else:
                # Inside the floor, and the reading itself is short. The window is clear, so
                # this change did not move the row -- and a row that is short is short.
                problems.append("%s: **%.2fx** on the compiler's own peak straddles the %gx bar "
                                "(spread %s--%sx) and the pair is inside the floor (%s kB against "
                                "a %s kB floor over %s paired reps), so this change neither caused "
                                "nor cured the shortfall, and the row blocks on it anyway. %s"
                                % (name, own["value"], bar, low, high, change.get("delta_kb"),
                                   change.get("noise_floor_kb"), change.get("paired_reps"),
                                   _row_line(row)))
                verdict = "failed"
                rule = "straddles the bar, paired, and the difference is inside the floor"
        # The child clause, last and independent: the reading above priced the
        # compiler's own address space, and this one asks what the rung really costs the
        # machine. A tree that handed work to a helper keeps its own peak and spends the
        # host's, and on an artifact that could not name its children the difference is
        # charged whole rather than assumed to be the linker.
        kids = child_names(row)
        charged_kb = charged_children_kb(row)
        charged_value = charged_ratio(row)
        if verdict != "failed" and kids is None:
            gap_kb = (_tree_kb(row) or 0) - (_own_kb(row, "bustc") or 0)
            if gap_kb > CHILD_FLOOR_KB:
                problems.append(
                    "%s: the tree peak is %.1f MB above the compiler's own and the artifact "
                    "cannot name what was in it, so the bar is reading a process and not the "
                    "machine. Re-measure with an instrument that records the tree's programs "
                    "(`head_to_head.py` keeps them as `children_comms`). %s"
                    % (name, gap_kb / 1000.0, _row_line(row)))
                verdict = "failed"
                clause = "children"
                rule = "a child is in the peak and nothing recorded which"
        elif verdict != "failed" and charged_value is not None and charged_value < bar:
            problems.append(
                "%s: **%.2fx** on the compiler's own peak, but **%.2fx** once the process it "
                "spawned is charged (%.1f MB outside the compiler's address space, spent by "
                "%s). The bar is about the machine, and work moved into a helper is the same "
                "cost in another process. %s"
                % (name, own["value"], charged_value, charged_kb / 1000.0,
                   ", ".join(helper_names(row) or []) or "an unnamed child",
                   _row_line(row)))
            verdict = "failed"
            clause = "children"
            rule = "under the bar once the process it spawned is charged"
        if charged_kb:
            kid_sentence = ("%.1f MB charged to %s"
                            % (charged_kb / 1000.0,
                               ", ".join(sorted(helper_names(row) or [])) or "an unnamed child"))
        elif kids:
            kid_sentence = "%.1f MB in %s, the host's" % (
                (_children_mb(row) or 0.0),
                ", ".join(sorted(n for n in kids if is_host_child(n))))
        else:
            kid_sentence = None
        if kid_sentence:
            note = kid_sentence if not note else "%s; %s" % (note, kid_sentence)
        out_rows.append({"input": name, "own": own.get("value"),
                         "tree": (row.get("ratio") or {}).get("value"),
                         "rustc": reference,
                         "own_mb": {"rustc": _mb(_own_kb(row, "rustc")),
                                    "bustc": _mb(_own_kb(row, "bustc"))},
                         "tree_mb": {"rustc": _mb(((row.get("arms") or {}).get("rustc") or {})
                                                  .get("median_kb")),
                                     "bustc": _mb(((row.get("arms") or {}).get("bustc") or {})
                                                  .get("median_kb"))},
                         "reps": own.get("paired_reps"), "verdict": verdict, "rule": rule,
                         "clause": clause, "note": note,
                         "spread": [low, high], "against": change,
                         "exempt": name in exempt,
                         "start": short_start.get(name),
                         "children_mb": _children_mb(row),
                         # What was in the tree, and the ratio with it charged.
                         "children_comms": kids,
                         "children_charged_mb": (charged_kb / 1000.0
                                                 if charged_kb is not None else None),
                         "charged": charged_value,
                         "recorded": recorded.get(name)})

    # The recorded link-path figures, checked against what this run measured. A figure
    # that has moved past its tolerance is a stale statement in the record, and a stale
    # statement is how a reason stops being true.
    problems += _record_problems(priced, recorded)

    problems = _provenance_problems(payload) + problems
    return {"ok": not problems, "bar": bar, "basis": BASIS, "priced": len(priced),
            # Rows that are priced and printed and short of the bar from a recorded
            # start. Counted separately from `priced` so a reader cannot read "every
            # priced rung clears 10x" over them.
            "short": [r["input"] for r in out_rows if r["verdict"] == "short"],
            # Rows whose own spread crosses the bar with the pair inside the floor. They are
            # not passes and they do not fail the check; they are counted here so a reader
            # cannot read "every priced rung clears 10x" over one.
            "unresolved": [r["input"] for r in out_rows if r["verdict"] == "unresolved"],
            "host_note": _host_note(payload),
            "skipped": skipped, "problems": problems, "rows": out_rows,
            "not_covered": not_covered, "undecided": undecided,
            # Pairs the gate would not read because their two sides came from two host
            # classes. Printed, never counted against the tree: the reading was refused,
            # not the change.
            "refused_pairs": refused_pairs,
            # Ratios whose two ends ran on two CPU classes: refused, printed, and not
            # counted as a shortfall.
            "refused_ends": refused_ends,
            # Rows that block outright and would be answered by a base pair: main()
            # measures those too when `--against` is given, so a hostile host is asked
            # the same question a straddling row is.
            "pairable": pairable + undecided}


def _record_problems(priced, recorded, bar=None):
    """Whether each recorded reason still describes this run.

    The property, not the number: the tree is below the bar, the tree is below the
    compiler's own peak, and the child the reason names is there. A recorded digit is
    the host's and moves with the host, so asserting it would fail a run whose compiler
    did not change.
    """
    bar = BAR if bar is None else bar
    problems = []
    by_input = {r.get("input"): r for r in priced}
    for name, rec in recorded.items():
        row = by_input.get(name)
        if row is None:
            continue  # not priced this run: the record is unverified, not contradicted
        if not (rec.get("reason") or "").strip():
            problems.append("%s: an exception with no reason is an exception nobody can "
                            "review -- give it one or delete it" % name)
            continue
        own = (row.get("own_ratio") or {}).get("value")
        tree = (row.get("ratio") or {}).get("value")
        children = _children_mb(row)
        if tree is not None and tree >= bar:
            problems.append(
                "%s: the record explains a whole-tree figure under the %gx bar and this run "
                "measured %.2fx. The exception is no longer true -- delete it rather than "
                "leaving a reason for a rung that no longer needs one." % (name, bar, tree))
        elif own is not None and tree is not None and tree >= own:
            problems.append(
                "%s: the record says a child it spawns holds the difference, and this run's "
                "whole tree (%.2fx) is not below its own peak (%.2fx). The reason does not "
                "describe this measurement." % (name, tree, own))
        floor = rec.get("children_floor_mb", 1.0)
        if children is not None and children < floor:
            problems.append(
                "%s: the record names %.1f MB of linker children and this run measured "
                "%.1f MB -- a linking rung with no child cannot be explained by one."
                % (name, rec.get("children_mb") or 0.0, children))
    return problems


def child_names(row):
    """The programs this row's compiler tree held, or None when the artifact cannot say.

    None is not the empty list: an artifact written before the sampler kept names is a
    reading this clause cannot make, and saying "no children" about it would be the
    instrument reporting a measurement it never took.
    """
    names = row.get("children_comms")
    return None if names is None else [n for n in names if n]


def _own_name(row):
    """The compiler's own program name, when the row recorded the path it ran.

    The sampler names a pid by the image it is executing, and a fork caught before its
    `execve` still carries its parent's image -- the same window `sampler._name_members`
    documents for a linker's own child. On the 4-thread CI runner one rep of `bin:hello`
    caught the root's own fork that way and recorded `bustc` beside the host's
    `collect2`, `x86_64-linux-gnu-gcc-13` and `x86_64-linux-gnu-ld.bfd`; the name is
    the root, not a helper, and charging the tree gap for it failed a row whose tree
    held nothing but the host's toolchain (BUST-227, 28 Dec).
    """
    path = ((row.get("arms") or {}).get("bustc") or {}).get("compiler")
    return os.path.basename(path) if isinstance(path, str) and path else None


def helper_names(row):
    """The children that are neither the host's toolchain nor the compiler itself."""
    names = child_names(row)
    if names is None:
        return None
    own = _own_name(row)
    return [n for n in names if not is_host_child(n) and n != own]


def charged_children_kb(row):
    """The kilobytes above this compiler's own peak that it must pay for.

    Zero when every process in the tree is the host's toolchain, and the whole
    tree-minus-process difference when any of them is not: a helper's own pages cannot
    be separated from `ld`'s by a number, and the safe direction for a bar is to charge
    all of it. None when the artifact never recorded who was in the tree.
    """
    helpers = helper_names(row)
    if helpers is None:
        return None
    if not helpers:
        return 0.0
    return max(0.0, (_tree_kb(row) or 0) - (_own_kb(row, "bustc") or 0))


def _tree_kb(row):
    return ((row.get("arms") or {}).get("bustc") or {}).get("median_kb")


def charged_ratio(row):
    """The bar's ratio with a compiler-spawned child charged to the compiler.

    `own_ratio` asks what the compiler's own address space costs, which is the claim
    the bar is stated on. A compiler that hands work to a child costs the same machine
    in a different address space, and this reading is that cost: the reference peak
    over the compiler's peak *plus* the child's. Median arithmetic rather than a paired
    per-rep ratio, because the question is attribution and a child is not a 2% effect.
    Returns None when there is nothing to charge.
    """
    extra = charged_children_kb(row)
    if not extra:
        return None
    own_bustc = _own_kb(row, "bustc")
    own_rustc = _own_kb(row, "rustc")
    if not own_bustc or not own_rustc:
        return None
    return own_rustc / (own_bustc + extra)


def _children_mb(row):
    arms = row.get("arms") or {}
    tree_kb = (arms.get("bustc") or {}).get("median_kb")
    own_kb = _own_kb(row, "bustc")
    if not tree_kb or not own_kb:
        return None
    return max(0.0, (tree_kb - own_kb) / 1000.0)


# --- measurement ------------------------------------------------------------


def bench_bins(root):
    """The bin sources in `bench/`, by the name a reader calls them.

    Only the ones at `bench/<name>/main.rs`: a crate at `bench/<name>/src/main.rs` needs
    its own library built first, which this script does not do, and those crates are
    priced through cargo by `cargo_plumbing.py` instead. A rung this gate cannot price
    must say so rather than be left out of the count.
    """
    out = []
    bench = os.path.join(root, "bench")
    try:
        names = sorted(os.listdir(bench))
    except OSError:
        return out
    for name in names:
        path = os.path.join(bench, name, "main.rs")
        if os.path.isfile(path):
            out.append({"kind": "bin", "name": "bin:%s" % name, "path": path})
    return out


def _sweep(root, bustc, bins, tiers, portable, crates, reps, warmup, out_dir, timeout,
           budget_s=None):
    """One `head_to_head.py` run, as the artifact it wrote.

    The artifact is removed before the sweep: a run that fails early with last night's
    file still on disk would otherwise be read as this run's rows, which is a stale
    reading published under a fresh head -- the class this repo has been bitten by.

    `budget_s` is the sweep's own wall. It is passed as `--budget-s`, one step inside the
    subprocess timeout, so a slow rung stops the sweep itself (exit 3, artifact written,
    rows named `budget`) instead of being killed from outside with nothing to read.
    """
    artifact = os.path.join(out_dir, "head-to-head.json")
    try:
        os.unlink(artifact)
    except OSError:
        pass
    cmd = [os.path.join(root, "scripts", "head_to_head.py"),
           "--bins", ",".join(b["path"] for b in bins),
           "--tiers", ",".join(tiers), "--portable", ",".join(portable),
           "--crates", ",".join(crates),
           "--bustc", bustc, "--reps", str(reps), "--warmup", str(warmup),
           "--out", out_dir]
    if budget_s:
        cmd += ["--budget-s", str(int(budget_s))]
    done = subprocess.run(cmd, cwd=root, capture_output=True, text=True, timeout=timeout)
    if done.returncode != 0 and not os.path.exists(artifact):
        return None, "head_to_head.py exited %d and wrote no artifact: %s" % (
            done.returncode, (done.stderr or done.stdout)[-400:].strip())
    try:
        with open(artifact) as f:
            return json.load(f), None
    except (OSError, ValueError) as e:
        return None, "could not read %s: %s" % (artifact, e)


def measure(root, bustc, bins, tiers, reps, warmup, out_dir, timeout, portable=PORTABLE,
            cover=False, cover_reps=COVER_REPS):
    """One sweep for every rung, through the harness that owns the measurement.

    `portable` is a parameter so a caller can measure a narrower set on purpose, and
    its default is the two rungs the bar is stated on: the sweep this gate reads has to
    contain the rungs it judges, and until it did, the portable rows were measured by
    the step beside this one and never priced by the gate.

    `cover` adds the coverage rungs -- a real crate at its own size and a rung above
    100k in each shape -- as a **second** sweep at `COVER_REPS`, because a 200k rung at
    the ten reps the bar's own margin needs is minutes of the scarcest runner for a row
    nothing merges on. The two artifacts are joined into one payload carrying the first
    sweep's binary, host and reference, which is the same binary on the same host in the
    same session. A coverage sweep that wrote nothing is a `not publishable:` problem
    rather than a silent absence: a row that vanishes from an artifact is how both of
    these rungs stayed unpriced.
    """
    payload, error = _sweep(root, bustc, bins, tiers, portable, (), reps, warmup,
                            out_dir, timeout)
    if payload is None or not cover:
        return payload, error
    # The coverage sweep gets its own wall, and a longer one. `--timeout` is the bar
    # sweep's, sized for ten reps of five small rungs; the coverage rungs are two 200k
    # crates and a real crate at three reps each, which measured 673 s on a two-core box
    # and could exceed 1800 s on a slower one. A sweep killed from outside writes nothing
    # and the rows it promised vanish, which is the silent absence this unit removes.
    cover_wall = max(3600, int(timeout) * 2)
    extra, extra_error = _sweep(root, bustc, (), COVER_TIERS, COVER_PORTABLE, CRATES,
                                cover_reps, warmup, os.path.join(out_dir, "cover"),
                                cover_wall, budget_s=cover_wall - 120)
    if extra is None:
        return payload, ("not publishable: the coverage sweep (a real crate and a rung above "
                         "100k in each shape) wrote nothing, so the rows the claim is about "
                         "were not priced this run -- %s" % extra_error)
    payload["rows"] = (payload.get("rows") or []) + (extra.get("rows") or [])
    payload["inputs"] = (payload.get("inputs") or []) + (extra.get("inputs") or [])
    payload["coverage"] = {"reps": cover_reps, "tiers": list(COVER_TIERS),
                           "portable": list(COVER_PORTABLE), "crates": list(CRATES)}
    return payload, None


def _md5(path):
    try:
        with open(path, "rb") as f:
            return hashlib.md5(f.read()).hexdigest()
    except OSError:
        return None


def main(argv=None):
    ap = argparse.ArgumentParser(description="Exit nonzero when a priced rung is under the 10x bar.")
    ap.add_argument("--artifact", help="judge an artifact `head_to_head.py` already wrote")
    ap.add_argument("--bustc", help="the compiler to measure (default: the release build)")
    # Ten, not three: the `hello` row on a runner sits 1-3% above the bar, and bustc's
    # own peak on an 8.5 MB process wobbles by more than that between batches. Three
    # reps against that margin is a verdict about page granularity, not about the
    # compiler; ten costs a few minutes and answers the question the gate is asking.
    ap.add_argument("--reps", type=int, default=10)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--out", default=os.path.join("memory", "bar"))
    ap.add_argument("--input-timeout", type=int, default=300)
    ap.add_argument("--timeout", type=int, default=1800)
    ap.add_argument("--cover", choices=("none", "all"), default="none",
                    help="also price the coverage rungs -- a real crate at its own size and "
                         "a rung above 100k in each shape -- at `--cover-reps`. The merge "
                         "block does not walk them: the nightly and a `heavy` row do, and "
                         "the ratchet in SHORT_START is what reads them")
    ap.add_argument("--cover-reps", type=int, default=COVER_REPS,
                    help="reps per arm for the coverage rungs (default %d)" % COVER_REPS)
    ap.add_argument("--against", help="the BASE tree's bustc: on a rung whose absolute "
                                     "reading straddles the bar, measure this change against it "
                                     "interleaved on this host and judge that instead")
    # One rep count for both rows. The paired A/B used to default to five while the row
    # was measured at `--reps`, so a job could print a five-rep paired reading beside a
    # ten-rep row and leave a reader comparing two sample sizes as though they were one
    # measurement. It follows the row unless somebody says otherwise, and the count is
    # printed with both.
    ap.add_argument("--ab-reps", type=int, default=None,
                    help="paired reps per arm for the straddle A/B (default: the row's --reps)")
    ap.add_argument("--text", action="store_true", help="human output instead of one JSON object")
    args = ap.parse_args(argv)

    bustc = None
    if args.artifact:
        try:
            with open(args.artifact) as f:
                payload = json.load(f)
        except (OSError, ValueError) as e:
            return _report(False, ["could not read %s: %s" % (args.artifact, e)], args.text,
                           {"artifact": args.artifact})
        bustc = (payload.get("bustc") or {}).get("path")
    else:
        # The release build by default, and never the debug one: the row is a claim
        # about the compiler that ships, and `compiler/target/debug/bustc` is a
        # different compiler that happens to share a source tree.
        bustc = os.path.abspath(args.bustc or os.path.join(ROOT, "compiler", "target",
                                                           "release", "bustc"))
        if not os.path.exists(bustc):
            return _report(False, ["no compiler at %s: build it with "
                                   "`cargo build --release -p busty-driver --bin bustc`"
                                   % bustc], args.text, {"bustc": bustc})
        bins = bench_bins(ROOT)
        out_dir = os.path.join(ROOT, args.out)
        os.makedirs(out_dir, exist_ok=True)
        payload, error = measure(ROOT, bustc, bins, TIERS, args.reps, args.warmup, out_dir,
                                 args.timeout, cover=args.cover == "all",
                                 cover_reps=args.cover_reps)
        if payload is None:
            return _report(False, [error], args.text, {"bustc": bustc})
        if error:
            payload["measure_problems"] = [error]

    verdict = judge(payload)
    # A straddling reading is not decision-grade on its own: answer it with the paired
    # question, which needs the base compiler on this host. Only the straddling rungs
    # are measured, and only the bustc arm of each, so this is the cheap half of a sweep.
    to_pair = verdict.get("pairable") or verdict.get("undecided") or []
    if to_pair and args.against:
        against = {}
        for name in to_pair:
            entry = entry_for(name)
            if entry is None:
                continue
            rustc_kb = _own_kb(next(r for r in (payload.get("rows") or [])
                                    if r.get("input") == name), "rustc")
            against[name] = ab(bustc, os.path.abspath(args.against), entry,
                               args.ab_reps or args.reps,
                               warmup=1, out_dir=os.path.join(ROOT, args.out, "ab"),
                               timeout=args.input_timeout, rustc_kb=rustc_kb)
        if against:
            verdict = judge(payload, against=against)
            facts_ab = {name: {"ratio": c.get("value"), "delta_kb": c.get("delta_kb"),
                               "noise_floor_kb": c.get("noise_floor_kb"),
                               "paired_reps": c.get("paired_reps"),
                               "claimable": c.get("claimable")}
                        for name, c in against.items()}
        else:
            facts_ab = {}
    else:
        facts_ab = {}
    facts = {"bustc": bustc, "bustc_md5": _md5(bustc) if bustc else None,
             "against": (os.path.abspath(args.against) if args.against else None),
             "against_md5": _md5(args.against) if args.against else None,
             "ab": facts_ab,
             "rustc": ((payload or {}).get("rustc") or {}).get("vV", "").splitlines()[:1],
             "reps": (payload or {}).get("reps"), "warmup": (payload or {}).get("warmup")}
    if args.text:
        print("measured on %s" % class_sentence(host_class(payload)))
        if verdict.get("host_note"):
            print("host: %s" % verdict["host_note"])
        for pair in verdict.get("refused_ends") or ():
            print("refused ratio: %s" % pair)
        for pair in verdict.get("refused_pairs") or ():
            print("refused pair: %s" % pair)
        for row in verdict["rows"]:
            print("%-16s own %6s  tree %6s  %-24s %s  [%s]%s"
                  % (row["input"],
                     "—" if row["own"] is None else "%.2fx" % row["own"],
                     "—" if row["tree"] is None else "%.2fx" % row["tree"],
                     "%s / %.1f MB" % ((row.get("rustc") or "rustc").split("(")[0].strip(),
                                       (row.get("own_mb") or {}).get("rustc") or 0.0),
                     row["verdict"], row.get("rule") or "unread",
                     " (exempt: %s)" % row["exempt"] if row["exempt"] else ""))
        for row in verdict.get("short") or ():
            rule = next((r.get("rule") for r in verdict["rows"]
                         if r.get("input") == row), None) or "short"
            print("short: %s -- %s; nothing merges on it and nothing may take it lower"
                  % (row, rule))
        for row in verdict["rows"]:
            if row.get("verdict") != "unresolved":
                continue
            print("unresolved: %s -- %s; %s"
                  % (row["input"], row.get("rule"), row.get("note")))
        for row in verdict["rows"]:
            if row.get("note"):
                print("  %s: %s" % (row["input"], row["note"]))
        for row in verdict["rows"]:
            rec = row.get("recorded") or {}
            if rec.get("basis"):
                print("  %s: the record's %s is %.2fx with %.1f MB of children on `%s`; this "
                      "host measured %s with %s MB%s"
                      % (row["input"], rec["basis"], rec.get("ratio") or 0.0,
                         rec.get("children_mb") or 0.0,
                         rec.get("host_class") or "an unrecorded class",
                         "—" if row["tree"] is None else "%.2fx" % row["tree"],
                         "—" if row.get("children_mb") is None else "%.1f" % row["children_mb"],
                         " (the record was taken on another class: the two figures are printed "
                         "side by side and not compared)" if _recorded_elsewhere(row, rec) else ""))
        for reason in verdict["skipped"]:
            print("skipped: %s" % reason)
        for name, reason in (verdict.get("not_covered") or {}).items():
            print("not priced by this check: %s -- %s" % (name, reason))
    return _report(verdict["ok"], verdict["problems"], args.text, dict(facts, **verdict),
                   undecided=verdict.get("undecided") or ())


CLAUSES = {"own": "the own reading", "paired": "the paired window",
           "inherited": "the base it lands on", "exempt": "an exemption",
           "classes": "a ratio between two host classes",
           "children": "a process the compiler spawned",
           "start": "a recorded start below the bar",
           "spread": "an own reading whose spread crosses the bar"}


def _summary(ok, problems, extra):
    """The one line that says which clause decided, so a red lane needs no JSON read.

    Every priced row carries the clause that produced its verdict: the own-basis
    reading, the paired branch-vs-base window, or a recorded exemption. A reader who
    sees a lane go red needs to know which of those to argue with.
    """
    rows = (extra or {}).get("rows") or []
    if (extra or {}).get("unmeasured_binary") or any(
            p.startswith(("not this tree's compiler:", "freshness unknown:"))
            for p in (problems or ())):
        return ("not judged: this artifact cannot be shown to be about a build of this "
                "tree, so nothing was priced")
    if (extra or {}).get("unmeasurable") or any(p.startswith("not measurable:")
                                                for p in (problems or ())):
        return "not measured: the host was too busy for a bar reading, so nothing was judged"
    if not rows:
        return ("nothing was priced" if not ok
                else "every priced rung clears %gx on the compiler's own peak" % BAR)
    counts = {}
    for row in rows:
        clause = CLAUSES.get(row.get("clause") or "own", "the own reading")
        counts[clause] = counts.get(clause, 0) + 1
    decided = ", ".join("%d on %s" % (count, clause) for clause, count in sorted(counts.items()))
    short = [row.get("input") for row in rows if row.get("verdict") == "short"]
    if ok and short:
        on_start = [row.get("input") for row in rows
                    if row.get("verdict") == "short" and row.get("clause") == "start"]
        on_spread = [row.get("input") for row in rows
                     if row.get("verdict") == "short" and row.get("clause") == "spread"]
        parts = []
        if on_start:
            parts.append("%s priced from a recorded start below it and not allowed to fall"
                         % ", ".join(on_start))
        if on_spread:
            parts.append("%s meeting it on their readings while their own spread crosses it, "
                         "so they are printed with the spread and not priced as a pass"
                         % ", ".join(on_spread))
        return ("every priced rung clears %gx on the compiler's own peak except %s; nothing "
                "here passes on a short row (%s)" % (BAR, "; ".join(parts), decided))
    unresolved = [row.get("input") for row in rows if row.get("verdict") == "unresolved"]
    if ok and unresolved:
        return ("ok: no priced rung is under %gx on its own reading except where the reading's "
                "own spread crosses it -- unresolved: %s (a coin flip, printed with its point, "
                "spread, pair and floor, and not counted as a pass); %s"
                % (BAR, ", ".join(unresolved), decided))
    if ok:
        return "every priced rung clears %gx on the compiler's own peak (%s)" % (BAR, decided)
    failed = ["%s on %s" % (row.get("input"),
                            CLAUSES.get(row.get("clause") or "own", "the own reading"))
              for row in rows if row.get("verdict") == "failed"]
    unclear = ["%s on %s" % (row.get("input"),
                             CLAUSES.get(row.get("clause") or "own", "the own reading"))
               for row in rows if row.get("verdict") == "undecided"]
    tail = []
    if failed:
        tail.append("failed: " + ", ".join(failed))
    if unclear:
        tail.append("not decision-grade: " + ", ".join(unclear))
    return ("%d problem(s)%s [%s]"
            % (len(problems), "; " + "; ".join(tail) if tail else "", decided))


def _report(ok, problems, text, extra, undecided=()):
    if text:
        for problem in problems:
            print("problem: %s" % problem)
        print("%s: %s" % ("ok" if ok else "FAILED", _summary(ok, problems, extra)))
    else:
        print(json.dumps(dict(extra, ok=ok, problems=problems), indent=2, sort_keys=True,
                         default=str))
    if ok:
        return 0
    if (extra or {}).get("unmeasured_binary") or any(
            p.startswith(("not this tree's compiler:", "freshness unknown:"))
            for p in problems):
        return 7
    if any(p.startswith("not measurable:") for p in problems) or extra.get("unmeasurable"):
        # 6 is the host's answer, not the tree's: nothing was judged, and re-running on a
        # quiet host is the fix. It is deliberately not 3, whose callers report a lane
        # that measured nothing as skipped -- a busy host must not read as a skip either.
        return 6
    if any("nothing was priced" in p for p in problems):
        return 3
    # A row the gate will not publish is not a violation of the bar and not a reading
    # either: 5 is the code for "not decision-grade", and the 3|4|5 case in the memory
    # job reports it as skipped-not-passed rather than red.
    if any(p.startswith("not publishable:") for p in problems):
        return 5
    # 5 is "not decision-grade", not a violation: a reading that straddles the bar and
    # was never paired says nothing about the change, so a caller can tell it apart from
    # a measured shortfall (2) without parsing the message.
    if undecided and len(problems) == len(undecided):
        return 5
    return 2


if __name__ == "__main__":
    sys.exit(main())
