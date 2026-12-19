#!/usr/bin/env python3
"""Publish one head-to-head memory row under a pull request, updated in place.

The job that runs this measures `bustc` against `rustc` on one rung, `hello` as
`--crate-type bin`, with `scripts/head_to_head.py` and nothing else: this file is
the writer. One rung because the lib rung already has an owner -- `memory` runs
the same script at `--tiers 10k` on every pull request -- and a second sweep of it
here would be one quantity measured twice, on another host. `hello` is the rung
nothing else measures, and the only one whose peak carries a child: the linker
both arms spawn. The comment says all of that in words, including where the lib
rung lives. It renders
the comment from the harness's artifact -- never from a second measurement, so
the number under the pull request is the number on disk -- and it updates the
comment it wrote before, found by a hidden marker, so a branch pushed ten times
ends with one comment rather than ten.

What the comment has to carry, because a ratio without it is not publishable:

  * the binary's md5 (and sha256, and the profile it was built with), so a row
    names the compiler it measured rather than "the branch";
  * `rustc -vV`, read by the harness in the directory the arm ran in;
  * **both denominators**: the canonical reference `rustc <version>` on the face
    of the table's header and of every row -- the graded class's pin, which is
    what the bar's ratio is a multiple of -- and, beside that ratio, the same
    row's reading against the gate toolchain, with `rustc <version>` spelled;
  * each input's sha256 -- the source file's for `hello` -- and, for a tier, the
    generated tree's digest plus `src/lib.rs`'s own;
  * the 1-minute load as each arm started, per rung, per arm;
  * the rep count, the interleaving and the ratio's observed range.

A memory ratio has two members and neither is a footnote. `rustc 1.96.1` and
`rustc 1.100.1` are worth up to 15% of the same physical row at the larger rungs
(BUST-857: 9.209x against the first, 8.977x against the second, on one binary and
one fixture), so a row that names one number has not said which compiler it beat.

A measurement that did not happen is a comment too. Every way `bustc` can fail
to produce a peak -- a refusal, a wall, a missing binary, a harness that died --
is rendered as **could not measure** with the reason it printed, because a
blank or a green zero reads as a measurement that came out at zero.

This never blocks a merge: it is not a required check, and it exits 0 for every
measurement outcome, including "could not measure". It exits 3 only when it
could not write the comment at all, which is this file's own bug.

  ./scripts/pr_memory_comment.py --artifact memory/pr-head-to-head/head-to-head.json \\
      --repo kridaydave/bustycom --pr 291
  ./scripts/pr_memory_comment.py --artifact memory/pr-head-to-head/head-to-head.json --dry-run
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The token a reader never sees and this script never forgets. It is the whole of
# the "one comment, not ten" rule: the next run finds this string in the body it
# wrote before and edits that comment instead of adding another. Changing it
# orphans every comment it wrote.
MARKER = "<!-- busty-memory-comment: v1 -->"

# The command the job runs, and the one the comment prints. `--bustc` is named
# because `head_to_head.py` has no default for it: a row measured on a debug `bustc`
# answers a question nobody asked, and the harness's silent default to one is how the
# `memory/head-to-head` block published a debug emitter as the sweep.
COMMAND = ("./scripts/head_to_head.py --bins hello --tiers '' --portable '' "
           "--bustc \"$PWD/compiler/target/release/bustc\" "
           "--rustc 1.96.1 --rustc-alt 1.100.1 "
           "--reps 5 --warmup 1 --budget-s 240 --input-timeout 120 "
           "--out memory/pr-head-to-head --text")


def _sha256(path):
    digest = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    return digest.hexdigest()


def _md5(path):
    digest = hashlib.md5()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    return digest.hexdigest()


def _mb(kb):
    """A peak, or an em dash: a cell with no reading must not print `None`."""
    return "—" if kb is None else "%.1f MB" % (kb / 1000.0)


RUSTC_VERSION = re.compile(r"rustc (\d+\.\d+\.\d+)")


def _reference_name(ref):
    """`rustc 1.96.1` for a reference block, and None when it named nothing."""
    if not ref:
        return None
    version = ref.get("version")
    if not version:
        match = RUSTC_VERSION.search(ref.get("vV") or "")
        version = match.group(1) if match else None
    if version:
        return "rustc %s" % version
    first = (ref.get("vV") or "").strip().splitlines()
    return first[0].strip() if first else None


def _load(arm):
    """`0.32–0.32` for the 1-minute load as this arm's measured reps started."""
    rng = arm.get("load1_before") or {}
    if rng.get("min") is None:
        return "-"
    if rng["min"] == rng["max"]:
        return "%.2f" % rng["min"]
    return "%.2f–%.2f" % (rng["min"], rng["max"])


def _own_ratio(row):
    """The ratio the row leads with: the compiler process against the compiler process.

    An artifact written before `own_ratio` existed carries one ratio over the whole
    tree and nothing else. Falling back to it keeps those rows renderable and never
    invents a number: an old comment keeps the number it was posted with.
    """
    return row.get("own_ratio") or row.get("ratio") or {}


def _claimed_cell(ratio, loser="against bustc"):
    """A ratio, and — when it cannot be claimed — *why* it cannot.

    Three states, and conflating the last two is the defect this repository already
    paid for once: a value at or below the noise floor is not a measurement of anything,
    while a resolved difference in rustc's favour is a measurement going the wrong way.
    Calling the second "inside the floor" hides the one result a reader most needs.
    """
    if ratio.get("value") is None:
        return "—"
    if ratio.get("claimable"):
        return "**%.2fx**" % ratio["value"]
    if ratio.get("resolved"):
        return "%.2fx (%s)" % (ratio["value"], loser)
    return "— (inside the floor)"


def _ratio_cell(row):
    """The ratio, only when this run's own floor allows it to be claimed."""
    return _claimed_cell(_own_ratio(row), loser="rustc lower")


def _range_cell(row):
    ratio = _own_ratio(row)
    rng = ratio.get("range")
    if not rng or not ratio.get("claimable"):
        return "—"
    return "%.2f–%.2f" % (rng[0], rng[1])


def _tree_ratio_cell(row):
    """The whole-tree ratio, beside the own one. Never a headline, never hidden."""
    ratio = row.get("ratio") or {}
    own = _own_ratio(row).get("value")
    if ratio.get("value") is not None and own is not None and abs(ratio["value"] - own) <= 1e-9:
        return "same as own"
    cell = _claimed_cell(ratio, loser="rustc lower")
    return cell.replace("**", "")


def _alt_cell(row):
    """The same row against the gate toolchain, or the reason there is no figure.

    It is a reading, not a second headline: the canonical ratio is the one the bar
    is judged on, and this shows what the same binary and the same rung read against
    the compiler `--gate` runs. A reference that did not measure is named as that --
    never a zero, never a blank that could be read as one.
    """
    alt = row.get("alt")
    if not alt:
        return "— (not measured)"
    ratio = alt.get("own_ratio") or {}
    if ratio.get("value") is None:
        return "— (not measured)"
    return _claimed_cell(ratio, loser="rustc lower").replace("**", "")


def _own_median(arm):
    """The arm's own `VmHWM` over its reps: the middle reading, not the largest.

    The median because that is what the harness's own median is, and the two columns
    have to be the same statistic: a noisy rep must not set the number a reader takes
    away.
    """
    peaks = [p for p in (arm.get("process_peak_kb") or []) if p]
    return sorted(peaks)[len(peaks) // 2] if peaks else None


def _children(row):
    """How much of each arm's whole-tree peak was a process the compiler spawned."""
    out = {}
    for name in ("rustc", "bustc"):
        arm = (row.get("arms") or {}).get(name) or {}
        tree, own = arm.get("median_kb"), arm.get("process_peak_kb")
        own_med = None
        if own:
            own_med = sorted(own)[len(own) // 2]
        out[name] = (None if tree is None or own_med is None else max(0, tree - own_med), own_med)
    return out


def _rung_name(row):
    if row.get("kind") == "bin":
        return "`%s`" % row.get("label")
    if row.get("kind") == "tier":
        return "`tier:%s`" % row.get("label")
    return "`%s`" % row.get("input")


def _crate(row):
    kind = row.get("crate_type") or "lib"
    if kind == "bin":
        return "`bin` (links an executable)"
    return "`lib` (%s lines)" % format(row.get("lines") or 0, ",")


def _spawns(row):
    if row.get("children"):
        return "yes: both arms spawn `cc` to link"
    return "no: a lib compile links nothing"


def _stop_reason(row):
    """One line on why a rung has no ratio, from what the harness recorded."""
    stop = row.get("refused") or row.get("timeout") or {}
    if row.get("status") == "timeout":
        wall = (stop.get("wall_ms") or 0) / 1000.0
        return ("`%s` was still compiling at the %d s wall (peak before the kill %s); "
                "not a measurement and not a refusal"
                % (row.get("input"), round(wall), stop.get("peak_before_timeout_mb")))
    if stop.get("first_error"):
        return "`%s` refused: `%s` (%d error(s)); no peak, so no ratio" % (
            row.get("input"), stop["first_error"], stop.get("errors") or 0)
    if stop.get("signal"):
        return "`%s` was killed by `%s` at %s MB" % (row.get("input"), stop["signal"],
                                                     stop.get("peak_before_refusal_mb"))
    return "`%s` produced no peak (status `%s`)" % (row.get("input"), row.get("status"))


def _facts(payload, command):
    """Every identity the numbers depend on, read from the artifact and the tree."""
    bustc = payload.get("bustc") or {}
    path = bustc.get("path")
    md5 = bustc.get("md5") or (_md5(path) if path else None)
    sha256 = bustc.get("sha256") or (_sha256(path) if path else None)
    rustc = (payload.get("rustc") or {}).get("vV") or ""
    rust_version = rustc.splitlines()[0].strip() if rustc.strip() else "-"
    host_line = next((line.split(":", 1)[1].strip() for line in rustc.splitlines()
                      if line.startswith("host:")), "")
    # Both denominators. The canonical one is the bar's -- if the artifact's reference
    # block is missing (an older artifact), the version is read off `rustc.vV`, which
    # is the same compiler the canonical ratio was taken against.
    reference = payload.get("reference") or {}
    canonical_name = (_reference_name(reference.get("canonical"))
                      or (_reference_name({"vV": rustc}))
                      or "-")
    alt_name = _reference_name(reference.get("alt"))
    sources = {}
    for entry in payload.get("inputs") or []:
        sources[entry.get("name")] = entry
    host = payload.get("host") or {}
    noise = (host.get("noise") or {}).get("level")
    return {"md5": md5, "sha256": sha256, "profile": bustc.get("profile"),
            "head_sha": payload.get("head_sha"), "head_dirty": payload.get("head_dirty"),
            "rust_version": rust_version, "host_line": host_line,
            "reference": canonical_name, "alt_reference": alt_name,
            "cpu": host.get("cpu"), "kernel": host.get("kernel"), "noise": noise,
            "hostname": host.get("hostname"),
            "sources": sources, "command": command}


def render(payload, facts, sha=None, run_url=None):
    """The comment body, from the artifact alone."""
    lines = [MARKER,
             "### bustc against rustc: peak memory, measured on this pull request",
             ""]
    if payload is None:
        return "\n".join(lines + _could_not_measure(facts, sha, run_url), ) + "\n"

    rows = payload.get("rows") or []
    measured = [r for r in rows if r.get("status") == "measured"]
    lines.append("The link-path rung%s, both compilers, one host, one job, interleaved. "
                 "Informational: not a required check, and it never blocks a merge."
                 % ("" if len(measured) == 1 else "s"))
    lines.append("")
    # Both denominators, each with its version on its face: a version column, because a
    # prose sentence above a table is what stopped a reader noticing which compiler a
    # row had beaten.
    alt_header = ("**ratio (own), %s** (the gate toolchain)" % facts["alt_reference"]
                  if facts.get("alt_reference") else "ratio (own), the gate toolchain")
    lines.append("| rung | reference | `--crate-type` | rustc own | bustc own "
                 "| **ratio (own), %s** | ratio range | %s | whole tree (rustc / bustc) "
                 "| tree ratio | spawns children |"
                 % (facts.get("reference") or "rustc", alt_header))
    lines.append("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |")
    for row in rows:
        arms = row.get("arms") or {}
        rustc_arm, bustc_arm = arms.get("rustc") or {}, arms.get("bustc") or {}
        tree = ("%s / %s" % (_mb(rustc_arm.get("median_kb")), _mb(bustc_arm.get("median_kb")))
                if bustc_arm.get("median_kb") else "—")
        lines.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |"
                     % (_rung_name(row), facts.get("reference") or "rustc", _crate(row),
                        _mb(_own_median(rustc_arm)), _mb(_own_median(bustc_arm)),
                        _ratio_cell(row), _range_cell(row), _alt_cell(row), tree,
                        _tree_ratio_cell(row), _spawns(row)))
    lines.append("")
    lines.append(_reference_paragraph(facts, rows))
    lines.append("")
    lines.append("**Which number is which.** *own* is the compiler process's high-water mark "
                 "(`VmHWM`) — the peak of the process doing the compiling, and the number a "
                 "claim about a compiler is about. *whole tree* is that process plus every "
                 "child it spawns, which on a rung that links is the system linker and its "
                 "own children. Both are recorded for every row and neither is derived from "
                 "the other.")
    lines.append("")
    lines.append(_speed_table(rows))
    lines.append("")
    if not measured:
        lines.append("**could not measure**: no rung produced a peak from both arms.")
        for row in rows:
            lines.append("- " + _stop_reason(row))
        lines.append("")
        return "\n".join(lines + _dependencies(facts, payload, sha, run_url)) + "\n"
    for row in rows:
        if row.get("status") != "measured":
            lines.append("- **could not measure** " + _stop_reason(row))
    if any(r.get("status") != "measured" for r in rows):
        lines.append("")

    lines.append("The whole-tree column is the 10 ms sum of `VmRSS` over each compiler's "
                 "process tree, so it overstates the footprint of a link by the pages the "
                 "parent and the child share.")
    lines.append("")
    lines.append("**Which rung carries children.** " + _children_paragraph(rows))
    lines.append("")
    lines.append("**Where the lib rung is.** " + _lib_rung_paragraph(run_url))
    lines.append("")
    lines.append("**The 10x bar.** " + _bar_paragraph(measured))
    lines.append("")
    return "\n".join(lines + _dependencies(facts, payload, sha, run_url)) + "\n"


def _reference_paragraph(facts, rows):
    """Which compiler the ratio is a multiple of, and what the other denominator reads.

    A memory ratio has two members. The record's published 9.19x at 444k lines is 9.209x
    against `rustc 1.96.1` -- the graded class's pin, and the bar's canonical denominator
    -- and 8.977x against `rustc 1.100.1`, which is what `--gate` runs: same binary,
    same fixture, same session, 0.23 ratio points apart, and 2.28 on the fanout shape.
    So both are published, each named, and neither is ever shown alone.
    """
    canonical = facts.get("reference") or "the canonical reference"
    alt = facts.get("alt_reference")
    parts = ["**Which compiler the ratio beats.** The **ratio (own)** column is `bustc`'s "
             "own peak against **%s**, the graded class's pin and the bar's canonical "
             "denominator." % canonical]
    if alt:
        parts.append("The column beside it is the same rung and the same `bustc` series "
                     "against **%s**, the toolchain the `--gate` lane runs, measured in the "
                     "same rounds and the same reps -- a second reference, never a second "
                     "headline." % alt)
    else:
        parts.append("No second reference compiler was recorded for this artifact, so the "
                     "gate toolchain's reading of this row is not published here; a row that "
                     "names one number has not said which compiler it beat.")
    spent = [r for r in rows if (r.get("alt") or {}).get("refused")]
    if alt and spent:
        parts.append("On %s the gate toolchain's arm did not measure (%s), which is why that "
                     "cell says so rather than carrying a number."
                     % (", ".join(_rung_name(r) for r in spent),
                        spent[0]["alt"]["refused"].split(";")[0].lower()))
    return " ".join(parts)


def _speed_table(rows):
    """Why this comment carries no time row, in the artifact's own words.

    It used to print both arms' wall and CPU beside a ratio, "nothing here is gated --
    the spread is published beside the ratio". Both figures were wrong and one was 3x
    wrong: `head_to_head.py` reads its peak by freezing the child (`SIGSTOP`) and walking
    its page tables on every new high-water mark, so the clock it records includes the
    sampler's stops -- the same `tier:10k` compile reads 740 ms through plain fork/exec
    and 1,742-2,308 ms through the harness, and a 12 MB `bustc` loses far less than a
    222 MB `rustc` to the same treatment. A figure that can be 3x wrong is not published
    here at all; the sentence the harness put on the row is.
    """
    reason = None
    for row in rows:
        for key in ("wall_ratio", "cpu_ratio"):
            refused = (row.get(key) or {}).get("refused")
            if (row.get(key) or {}).get("publishing") == "refused" and refused:
                reason = refused
                break
        if reason:
            break
    if not reason:
        return ("**Time**: not published from this sweep. A wall or CPU ratio belongs to a "
                "timer that reads nothing of the target's `/proc`; this harness freezes the "
                "child to read its peak, so the two are different measurements and this "
                "comment does not divide one by the other.")
    return "**Time**: not published from this sweep. " + reason.capitalize() + "."


def _children_paragraph(rows):
    bins = [r for r in rows if r.get("children")]
    libs = [r for r in rows if not r.get("children")]
    parts = []
    for row in bins:
        children = _children(row)
        parts.append("%s links a binary, so **both arms spawn the system linker `cc`** and that "
                     "child is inside both peaks (%s of rustc's %s, %s of bustc's %s). Its ratio "
                     "is a link-path number, not a compiler-only one."
                     % (_rung_name(row), _mb(children["rustc"][0]),
                        _mb((row["arms"]["rustc"] or {}).get("median_kb")),
                        _mb(children["bustc"][0]),
                        _mb((row["arms"]["bustc"] or {}).get("median_kb"))))
    if libs:
        parts.append("%s %s lib compile%s: `bustc` writes its `.rlib` in process and spawns "
                     "nothing, so each arm's `VmHWM` and its whole-tree peak are the same number "
                     "by construction — %s the rung that isolates the front end."
                     % (" ".join(_rung_name(r) for r in libs),
                        "is a" if len(libs) == 1 else "are",
                        "" if len(libs) == 1 else "s",
                        "this is" if len(libs) == 1 else "these are"))
    return " ".join(parts) if parts else "No rung measured."


def _lib_rung_paragraph(run_url):
    """Say where the lib rung is measured, so its absence here is not silence.

    `memory` runs the same script at `--tiers 10k` on every pull request. A second
    sweep of that tier in this job would be the same number taken twice, on another
    host, in another job -- and two numbers for one quantity is how a reader ends up
    quoting whichever one they saw first.
    """
    where = ("[the `memory` job of this run](%s)" % run_url) if run_url else "the `memory` job"
    return ("The `lib` rung (`--crate-type lib`), which links nothing and so carries no "
            "child, is measured once per pull request by %s, with this same script at "
            "`--tiers 10k`. This comment does not repeat it: that table is the other half "
            "of this row." % where)


def _bar_paragraph(measured):
    parts = []
    for row in measured:
        own = _own_ratio(row)
        ratio = own.get("value")
        if ratio is None or not own.get("claimable"):
            parts.append("%s: no ratio claimed (the difference is inside this run's floor)."
                         % _rung_name(row))
        elif ratio >= 10.0:
            parts.append("%s **%.2fx** on the compiler's own peak, above the bar."
                         % (_rung_name(row), ratio))
        else:
            parts.append("%s **%.2fx** on the compiler's own peak, below the bar on this input."
                         % (_rung_name(row), ratio))
        if not row.get("children") and own.get("value") and (row.get("ratio") or {}).get("value") is not None:
            parts.append("It spawns no child, so the whole-tree figure beside it is the same "
                         "process seen by the 10 ms sampler rather than its exact peak — which "
                         "is why the two ratios differ in the second decimal.")
        tree = (row.get("ratio") or {}).get("value")
        kids = _children(row)["bustc"][0] if row.get("children") else None
        if row.get("children") and tree and own.get("value"):
            parts.append("The same rung's whole tree is %.2fx: the other %s of its peak is "
                         "`cc`, `collect2` and `ld`, which a one-object link pays whoever "
                         "drives it, so that figure is a link-path floor and not a compiler "
                         "number." % (tree, _mb(kids)))
    return " ".join(parts)


def _dependencies(facts, payload, sha, run_url):
    """Everything a reader needs to reproduce the row, and the command that does."""
    lines = ["<details><summary>What these numbers depend on</summary>", ""]
    if sha:
        lines.append("- head: `%s`" % sha)
    if facts.get("head_sha"):
        lines.append("- the artifact was taken on tree `%s`%s"
                     % (facts["head_sha"][:12],
                        ", with the working tree moved past it" if facts.get("head_dirty")
                        else ""))
    if facts.get("md5") or facts.get("sha256"):
        lines.append("- `bustc` md5 `%s`, sha256 `%s`, profile `%s`"
                     % (facts.get("md5") or "-", (facts.get("sha256") or "-")[:16] + "…",
                        facts.get("profile") or "-"))
    if facts.get("rust_version"):
        lines.append("- `%s`" % facts["rust_version"]
                     + (" on `%s`" % facts["host_line"] if facts.get("host_line") else ""))
    # Both denominators with the identity that separates them: a version and an md5, so a
    # reader can say which binary's peak each ratio was a multiple of.
    reference = (payload or {}).get("reference") or {}
    for label, key in (("the bar's denominator", "canonical"), ("the gate toolchain", "alt")):
        ref = reference.get(key) or {}
        name = _reference_name(ref)
        if not name:
            continue
        digest = ref.get("md5") or "-"
        lines.append("- %s: `%s`, md5 `%s`%s"
                     % (label, name, digest,
                        " at `%s`" % ref["path"] if ref.get("path") else ""))
    for name, entry in (facts.get("sources") or {}).items():
        if not entry:
            continue
        digest = entry.get("sha256") or "-"
        kind = entry.get("kind")
        if kind == "bin":
            rel = os.path.relpath(entry["path"], ROOT) if entry.get("path") else name
            lines.append("- `%s` source sha256 `%s` ([%s](%s))" % (entry.get("label"), digest,
                                                                   rel, rel))
        else:
            lines.append("- `tier:%s` tree sha256 `%s` (`scripts/gen_fixture.py --tier %s`)"
                         % (entry.get("label"), digest, entry.get("label")))
            lib = os.path.join(entry.get("dir") or "", "src", "lib.rs")
            lib_sha = _sha256(lib) if os.path.isfile(lib) else None
            if lib_sha:
                lines.append("  - `src/lib.rs` sha256 `%s` (%s lines)"
                             % (lib_sha, format(entry.get("lines") or 0, ",")))
    if payload:
        loads = []
        for row in payload.get("rows") or []:
            for arm in ("rustc", "bustc"):
                a = (row.get("arms") or {}).get(arm) or {}
                loads.append("%s %s %s" % (_rung_name(row), arm, _load(a)))
        lines.append("- 1-minute load as each arm started: " + ", ".join(loads))
        # The CPU model is part of the claim. Two hosted runs of this job in one hour
        # read 3,096 kB and 4,592 kB of bustc's own text on `hello` -- an EPYC and a
        # Xeon -- so a ratio from this row is a claim about that class, and a
        # before/after pair is only a pair when the CPU model matches.
        lines.append("- measured on `%s`, kernel `%s`, noise `%s`: a ratio here is a claim "
                     "about that host class, and a before/after pair is only a pair when "
                     "`host.cpu` matches on both sides"
                     % (facts.get("cpu") or "an unnamed CPU",
                        facts.get("kernel") or "unrecorded",
                        facts.get("noise") or "unstated"))
        noise = (payload.get("host") or {}).get("noise") or {}
        before = noise.get("before") or {}
        after = ("after it `%s`" % (noise.get("level") or "unstated"))
        if noise.get("level") == "busy":
            after += ", because our own compiles sit in the 1-minute average"
        load = before.get("load") or {}
        threads = load.get("threads")
        where = ("%s thread%s" % (threads, "" if threads == 1 else "s")
                 if threads is not None else "an unstated number of threads")
        if load.get("normalized") is not None:
            where += " (%s per thread)" % load["normalized"]
        lines.append("- host noise before the sweep `%s`: load1 %s on %s, %s — which is why "
                     "the ratio is the paired one: the two arms alternate within each rep"
                     % (before.get("level") or "unstated", load.get("load1") or "—", where, after))
        lines.append("- reps %s measured (+%s warmup) per arm, order alternating, ratio = median "
                     "of the paired per-rep ratios; both arms given one identical argv per rung"
                     % (payload.get("reps"), payload.get("warmup")))
    lines += ["", "Reproduce it on any host:", "", "```",
              "git checkout " + (sha or "<head>"),
              "(cd compiler && cargo build --release -p busty-driver --bin bustc)",
              facts.get("command") or COMMAND,
              "md5sum compiler/target/release/bustc",
              "```", "",
              "The comment is rewritten in place on every push, matched by a hidden marker.",
              "</details>"]
    if run_url:
        lines += ["", "[the CI run that measured it](%s)" % run_url]
    return lines


def _could_not_measure(facts, sha, run_url):
    return ["**could not measure** — " + (facts.get("reason") or "no artifact was produced"),
            "",
            "No ratio is shown rather than a zero: a rung that did not measure has no peak "
            "to divide.",
            ""] + _dependencies(facts, None, sha, run_url)


def upsert(run, repo, pr, body, marker=MARKER, sleep=time.sleep):
    """Edit the comment this script wrote before, or add the first one.

    `gh api` is the client: the job already carries a token for it, and the body
    goes in on stdin so a long comment never meets an argument-length limit.
    """
    code, out = run(["gh", "api", "--paginate",
                     "repos/%s/issues/%s/comments?per_page=100" % (repo, pr),
                     "--jq", '.[] | select(.body | contains(%s)) | .id' % json.dumps(marker)])
    if code != 0:
        return None, "could not list the pull request's comments: " + out.strip()[:300]
    ids = [line.strip() for line in out.splitlines() if line.strip().isdigit()]
    payload = json.dumps({"body": body})
    for attempt in range(3):
        if ids:
            code, out = run(["gh", "api", "-X", "PATCH",
                             "repos/%s/issues/comments/%s" % (repo, ids[0]), "--input", "-"],
                            stdin=payload)
            what = "updated"
        else:
            code, out = run(["gh", "api", "-X", "POST", "repos/%s/issues/%s/comments" % (repo, pr),
                             "--input", "-"], stdin=payload)
            what = "posted"
        if code == 0:
            return what, out.strip()[:200]
        if attempt < 2:
            sleep(2 + attempt * 2)
    return None, "could not %s the comment: %s" % ("update" if ids else "post", out.strip()[:400])


def _event_pr():
    """The pull request this run is for, read from the environment Actions gives it.

    The event payload is the answer and `GITHUB_REF` (`refs/pull/296/merge`) is the
    fallback, because a step that learned the number only from a flag posted
    nothing at all: the first run of this job exited 2 with "--pr is empty" and
    left the pull request without its comment while the check stayed green.
    """
    path = os.environ.get("GITHUB_EVENT_PATH")
    if path:
        try:
            with open(path) as f:
                number = ((json.load(f) or {}).get("pull_request") or {}).get("number")
            if number:
                return str(number)
        except (OSError, ValueError):
            pass
    match = re.match(r"refs/pull/(\d+)/", os.environ.get("GITHUB_REF", ""))
    return match.group(1) if match else None


def shell_runner():
    def run(argv, stdin=None):
        done = subprocess.run(argv, cwd=ROOT, input=stdin, capture_output=True, text=True)
        return done.returncode, (done.stdout or "") + (done.stderr or "")
    return run


def main(argv=None):
    ap = argparse.ArgumentParser(prog="pr_memory_comment", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--artifact", default="memory/pr-head-to-head/head-to-head.json",
                    help="the JSON object `head_to_head.py` wrote")
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""),
                    help="owner/name (default: GITHUB_REPOSITORY)")
    ap.add_argument("--pr", default=None, help="pull request number (default: the event's)")
    ap.add_argument("--sha", default=os.environ.get("GITHUB_SHA", ""), help="head commit")
    ap.add_argument("--run-url", default="", help="a link to the CI run")
    ap.add_argument("--reason", default="", help="why there is no artifact, when there is none")
    ap.add_argument("--command", default=COMMAND, help="the command that reproduces the row")
    ap.add_argument("--summary", default="", help="append the rendered body to this file too")
    ap.add_argument("--dry-run", action="store_true", help="print the body; post nothing")
    args = ap.parse_args(argv)

    payload = None
    reason = args.reason
    try:
        with open(args.artifact) as f:
            payload = json.load(f)
    except (OSError, ValueError) as exc:
        reason = reason or "no readable measurement artifact at %s (%s)" % (args.artifact, exc)

    facts = _facts(payload or {}, args.command)
    facts["reason"] = reason
    body = render(payload, facts, sha=args.sha or None, run_url=args.run_url or None)
    if args.summary:
        try:
            with open(args.summary, "a") as f:
                f.write(body + "\n")
        except OSError as exc:
            print("::warning::could not add the row to the step summary: %s" % exc)

    if args.dry_run:
        sys.stdout.write(body)
        return 0

    repo, pr = args.repo, args.pr or _event_pr()
    missing = [name for name, value in (("--repo", repo), ("--pr", pr)) if not value]
    if missing:
        print("::error::a pull request to comment on is required: %s is empty"
              % " and ".join(missing))
        return 2
    what, detail = upsert(shell_runner(), repo, pr, body)
    if not what:
        print("::error::" + detail)
        return 3
    print("%s the measurement comment on %s#%s" % (what, repo, pr))
    return 0


if __name__ == "__main__":
    sys.exit(main())
