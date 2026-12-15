#!/usr/bin/env python3
"""Measure what hosting one proc-macro expansion costs, and render the decision
block from the artifact.

The question this answers is the one `docs/proc-macro-hosting.md` records: a proc
macro is a dylib, and a compiler can either load it into its own process (rustc's
route — rustc spawns nothing) or answer it from a host process (rust-analyzer's
route). Both are measured here on this device, for one `#[derive(Greeting)]`
expansion of a dylib the real rustc built:

  --stage empty     the host binary, no dylib loaded: its own process floor
  --stage load      the same binary after `dlopen`ing the fixture dylib
  --stage expand    ... and after one expansion
  --stage expand5   ... and after five, so a per-expansion cost is visible
  the process arm   a child host, one request over its pipe, its own VmHWM

  ./scripts/macro_host_cost.py --measure          # measure, one JSON object on stdout
  ./scripts/macro_host_cost.py --write            # measure, write the artifact, render the page
  ./scripts/macro_host_cost.py                    # check the committed page against the artifact
  ./scripts/macro_host_cost.py --check
  ./scripts/macro_host_cost.py --mutate           # ... and require every number in it to be gated:
                                                  #     each rendered number, each published row
                                                  #     removed, and each artifact value the block
                                                  #     is rendered from
  ./scripts/macro_host_cost.py --text

Exit 0 when the page re-derives and no mutation passes, 2 on any disagreement, 4
when the artifact is missing, empty, structurally broken, or does not re-derive
from its own stages and the committed pin — a page rendered from nothing, or from a
figure its own table contradicts, is not a page that passed.

The artifact records four rustc releases, and only three of them are this bridge's.
`subject.built_by_rustc` is the release that built the fixture dylib,
`host.host_rustc` is the release that built the host that expanded it, and each
stage's `rustc` is the release the host binary names for itself; all three must be
the pin in `compiler/rust-toolchain.toml`, because the bridge's ABI is locked to it.
`host.ambient_rustc` is the machine's *default* rustc — whatever `rustc` resolves to
outside `compiler/` — and no build here uses it: it is recorded so a reader can see
which release the machine was not using. It is never compared to the pin.

`--out` names an artifact other than the committed one, which is how a reviewer
opens the artifact a CI run uploaded: that artifact is held to its own stages and
the committed pin — every published row present and re-derived from them, as the
committed artifact is — and not to this page, which is rendered from the committed
artifact and is a reading of another host.

The readings are host ones (`VmHWM`, a peak the kernel may lower under reclaim), so
they are re-measured rather than compared across machines: `--write` on this device,
the block from the artifact. Wall times are recorded, and published as a claim only
when the host's own `noise` record says its differences are claimable: a busy host
reports `can_claim_differences: false`, and then every row and sentence that would
call a wall reading usable says so instead.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import textwrap

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PAGE = os.path.join(ROOT, "docs", "proc-macro-hosting.md")
ARTIFACT = os.path.join(ROOT, "compiler", "slice", "macro-host-cost.json")
FIXTURE = os.path.join(ROOT, "compiler", "slice", "derive", "src", "lib.rs")
TOOLCHAIN = os.path.join(ROOT, "compiler", "rust-toolchain.toml")
WORKSPACE = os.path.join(ROOT, "compiler")
HOST = os.path.join(WORKSPACE, "target", "debug", "busty-macro-host")

BEGIN = "<!-- macro-host-cost (rendered from compiler/slice/macro-host-cost.json by scripts/macro_host_cost.py) -->"
END = "<!-- /macro-host-cost -->"

STAGES = ["empty", "load", "expand", "expand5", "process"]
# The stages that run inside one process and are compared with each other. The
# child-process stage is a different population, so it cannot bound their deltas.
IN_PROCESS = ["empty", "load", "expand", "expand5"]
SPREAD_BASIS = "the in-process stages (empty, load, expand, expand5); the child-process stage is one population away and does not bound their deltas"
# What each stage's name claims it did. A row that expanded fewer times is a
# stage that did not do its work, and the artifact must not carry it.
EXPECTED_EXPANSIONS = {"empty": 0, "load": 0, "expand": 1, "expand5": 5, "process": 1}
REPS = 7

# The derived rows' names, one constant each so the measurement, the renderer and
# the check cannot disagree about which row is which.
LOAD_ROW = "opening and scanning the proc-macro dylib in a compiler-shaped process"
EXPANSION_ROW = "one expansion above the loaded and scanned dylib"
IN_PROCESS_EXPANSION_ROW = "one expansion in a compiler-shaped process (open, scan, dlopen, expand)"
FIVE_ROW = "five expansions above one"
LOAD_WALL_ROW = "opening and scanning a proc-macro dylib (scan + dlopen), wall"
EXPANSION_WALL_ROW = "one expansion's stage (open, scan, dlopen, one expansion), wall"
DERIVED_ROWS = [LOAD_ROW, EXPANSION_ROW, IN_PROCESS_EXPANSION_ROW, FIVE_ROW, LOAD_WALL_ROW, EXPANSION_WALL_ROW]
# The two rows the block prints from a stage rather than from a derived row: the
# child-process stage in the stage table, and its peak in the readings table. Both
# are published rows, so a block that stops carrying one has lost a number the
# prose beside it still points at.
PROCESS_STAGE_LABEL = "process (child host, one request)"
PROCESS_ROW = "a child host's peak, one expansion"
# The wall rows and the stage each one's median comes from.
WALL_ROWS = {LOAD_WALL_ROW: "load", EXPANSION_WALL_ROW: "expand"}
# The decimals a wall row is recorded with. Milliseconds over a whole run are a
# fraction of one, so whole milliseconds record `0` and lose the reading.
WALL_DECIMALS = 3
RECORD_SEPARATOR = "\u001e"


class NoSubject(Exception):
    """The artifact a block is rendered from is missing, empty or short: fail."""


def pinned_toolchain():
    """The release `compiler/rust-toolchain.toml` names.

    The bridge is unstable and version-locked, so the workspace pins one release;
    a measurement whose host was built by anything else is a measurement of another
    protocol, which is why the artifact records the pin beside the reading.
    """
    try:
        with open(TOOLCHAIN) as f:
            text = f.read()
    except OSError as e:
        raise NoSubject("compiler/rust-toolchain.toml: %s" % e)
    match = re.search(r'^channel\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        raise NoSubject("compiler/rust-toolchain.toml names no channel")
    return match.group(1)


def wall_value(median_ms):
    """A wall median as it is recorded: milliseconds to `WALL_DECIMALS`.

    These readings are fractions of a millisecond, so a whole-millisecond record
    prints `0` and the reading is gone. A median that is not zero but rounds to
    zero at this precision is refused rather than published as `0` — the same rule
    as a stage that expanded nothing: an instrument that cannot show the reading
    does not get to report that there was none.
    """
    value = round(median_ms, WALL_DECIMALS)
    if median_ms and not value:
        raise NoSubject(
            "a wall median of %r ms records as 0 at %d decimals: the reading is lost"
            % (median_ms, WALL_DECIMALS))
    return value


def wall_label(claimable):
    """What a wall row is labelled: the host's noise decides, never a constant."""
    return "measured, claimable" if claimable else "measured, not claimable"


def wall_basis(claimable):
    """What a wall row's `from` cell says this reading is worth."""
    return "claimable" if claimable else "not claimable"


def derived_rows(stages, claimable):
    """Every derived row, computed from the stage readings and the host's noise.

    One function writes the artifact's rows and one checks them, so a row cannot
    drift from the stages it is derived from: the published value is the delta, or
    the spread when the delta is inside it, and `within_spread` says which. The
    two wall rows are the only rows whose claimability depends on the host, so
    their label and their `from` text follow `noise.claimable` rather than being
    typed: an artifact that says `claimable: true` and labels a wall row "not
    claimable" contradicts itself in one file.
    """
    medians = {stage["stage"]: int(statistics.median(stage["vm_hwm_kb"])) for stage in stages}
    walls = {stage["stage"]: wall_value(statistics.median(stage["wall_ms"])) for stage in stages}
    spread_kb = max(
        max(stage["vm_hwm_kb"]) - min(stage["vm_hwm_kb"])
        for stage in stages if stage["stage"] in IN_PROCESS)

    def bound(delta):
        inside = abs(delta) <= spread_kb
        return (spread_kb if inside else delta, inside)

    load_delta, load_inside = bound(medians["load"] - medians["empty"])
    one_delta, one_inside = bound(medians["expand"] - medians["load"])
    whole_delta, whole_inside = bound(medians["expand"] - medians["empty"])
    five_delta, five_inside = bound(medians["expand5"] - medians["expand"])
    return [
        {"name": LOAD_ROW, "value": load_delta, "unit": "kB", "from": "`load` − `empty`",
         "label": "measured", "within_spread": load_inside},
        {"name": EXPANSION_ROW, "value": one_delta, "unit": "kB", "from": "`expand` − `load`",
         "label": "measured", "within_spread": one_inside},
        # The two rows above are the parts; this one is what the compiler would
        # pay for one expansion if it loaded the macro itself, which is the number
        # the decision is actually between.
        {"name": IN_PROCESS_EXPANSION_ROW, "value": whole_delta, "unit": "kB",
         "from": "`expand` − `empty`", "label": "measured", "within_spread": whole_inside},
        {"name": FIVE_ROW, "value": five_delta, "unit": "kB", "from": "`expand5` − `expand`",
         "label": "measured", "within_spread": five_inside},
        {"name": LOAD_WALL_ROW, "value": walls["load"], "unit": "ms",
         "from": "`load`, median wall (%s)" % wall_basis(claimable), "label": wall_label(claimable),
         "within_spread": False},
        {"name": EXPANSION_WALL_ROW, "value": walls["expand"], "unit": "ms",
         "from": "`expand`, median wall (%s)" % wall_basis(claimable), "label": wall_label(claimable),
         "within_spread": False},
    ]


def require_readings(artifact, strict=True):
    """Refuse an artifact this page cannot be rendered from, or that reads wrong.

    Every artifact, committed or a run's, must carry every published row and must
    re-derive each of them from its own stages and the pin. `strict` adds the form
    this recorder writes: a stage must name its release, and a wall row must record
    the millisecond's decimals. A foreign artifact (a CI run's, passed with `--out`)
    is not rendered, so a row it carries is checked at the precision it records —
    but its absence is still a contradiction, because a run's artifact is the one
    the workflow publishes.
    """
    stages = artifact.get("stages") or []
    if not stages:
        raise NoSubject("the artifact records no stage: a measurement of nothing is not a measurement")
    for stage in stages:
        name = stage.get("stage")
        if name not in EXPECTED_EXPANSIONS:
            raise NoSubject("stage %r is not a hosting stage" % name)
        if not stage.get("vm_hwm_kb"):
            raise NoSubject("stage %r carries no reading" % name)
        # A stage that exits 0 without doing its work is a green result wearing a
        # reading: an `expand` row with zero expansions is a measurement of nothing.
        expected = EXPECTED_EXPANSIONS[name]
        if stage.get("expansions") != expected:
            raise NoSubject(
                "stage %r expanded %r time(s), not %d: the stage did not do the work it names"
                % (name, stage.get("expansions"), expected))
        if stage.get("error"):
            raise NoSubject("stage %r recorded an error: %r" % (name, stage["error"]))
    seen = [stage["stage"] for stage in stages]
    if seen != STAGES:
        raise NoSubject("the artifact records stages %r, not %r" % (seen, STAGES))
    reps = artifact.get("reps")
    if not isinstance(reps, int) or reps < 1:
        raise NoSubject("the artifact records %r repetitions" % (reps,))
    for stage in stages:
        for kind in ("vm_hwm_kb", "vm_rss_kb", "wall_ms"):
            readings = stage.get(kind)
            if not isinstance(readings, list) or len(readings) != reps:
                raise NoSubject(
                    "stage %r carries %r %s readings under `reps: %d`: the artifact's own counts disagree"
                    % (stage["stage"], len(readings) if isinstance(readings, list) else readings, kind, reps))
            if not all(isinstance(value, (int, float)) for value in readings):
                raise NoSubject("stage %r has a %s reading that is not a number" % (stage["stage"], kind))
    if not artifact.get("derived"):
        raise NoSubject("the artifact carries no derived row: nothing to render")
    for row in artifact["derived"]:
        if row.get("name") not in DERIVED_ROWS:
            raise NoSubject("derived row %r is not a row this measurement publishes" % (row.get("name"),))
        if not isinstance(row.get("value"), (int, float)) or isinstance(row.get("value"), bool):
            raise NoSubject("derived row %r is not a numeric reading" % row.get("name"))
    if not artifact.get("subject", {}).get("fixture_sha256"):
        raise NoSubject("the artifact does not name the fixture it measured")

    # The pin is the workspace's, not the artifact's own: an artifact that agrees
    # with itself about a release the repository no longer pins is a reading of the
    # wrong bridge, however consistent it is. `host.ambient_rustc` — the machine's
    # default rustc, which builds neither side — is deliberately not in this list.
    pin = pinned_toolchain()
    subject = artifact.get("subject", {})
    host = artifact.get("host", {})
    for label, value in (
        ("the dylib's compiler", subject.get("built_by_rustc")),
        ("the artifact's pin", host.get("pin")),
        ("the measured host's compiler", host.get("host_rustc")),
    ):
        if value != pin:
            raise NoSubject(
                "%s is %r, not the pinned %r: the reading is of another bridge" % (label, value, pin))
    # Every stage ran the host binary, so every stage names the release that built
    # it. A stage whose release is another pin is the same defect one level down.
    for stage in stages:
        if "rustc" not in stage:
            if strict:
                raise NoSubject(
                    "stage %r names no compiler release: the bridge is version-locked" % stage["stage"])
            continue
        if stage["rustc"] != pin:
            raise NoSubject(
                "stage %r names rustc %r, not the pinned %r: the reading is of another bridge"
                % (stage["stage"], stage["rustc"], pin))

    # A reading the workflow took says which run took it. A reading taken on the
    # device carries no `ci` object, and both shapes are admissible; a `ci` object
    # that names only part of its run is provenance with a hole and is refused.
    ci = artifact.get("ci")
    if ci is not None:
        if not isinstance(ci, dict):
            raise NoSubject("the artifact records `ci` as %r, not an object naming the run that produced it" % (ci,))
        for key in ("head_sha", "run_id", "repository"):
            value = ci.get(key)
            if not isinstance(value, str) or not value.strip():
                raise NoSubject(
                    "the artifact's `ci` object does not name its %s: a partial run record is not provenance"
                    % key)

    # The arithmetic, recomputed from the stages: a hand-edited cell is the one edit
    # the mutation gate cannot see, because the renderer reads the same cell.
    recorded_spread = artifact.get("spread_kb")
    if recorded_spread != spread(artifact):
        raise NoSubject(
            "the artifact records a spread of %r kB, but the in-process stages span %d kB"
            % (recorded_spread, spread(artifact)))
    # Claimability is one fact, recorded once: every row and sentence that says
    # whether a wall reading is usable is recomputed from it, so an artifact
    # cannot publish `claimable: true` beside a row labelled "not claimable".
    claimable = artifact.get("noise", {}).get("claimable")
    if not isinstance(claimable, bool):
        raise NoSubject(
            "the artifact records noise.claimable as %r: a measurement that does not say whether its "
            "readings are claimable is one the page cannot label" % (claimable,))
    # `busty doctor`'s two levels, and its rule: a difference is claimable on a
    # quiet host and not on a busy one. The artifact records the flag twice, so the
    # two records must agree with each other as well as with every row.
    level = artifact.get("noise", {}).get("level")
    if level not in ("quiet", "busy"):
        raise NoSubject("the artifact records noise.level %r, not a `busty doctor` level" % (level,))
    if claimable != (level == "quiet"):
        raise NoSubject(
            "the artifact records noise.level %r with noise.claimable %r: the two records disagree"
            % (level, claimable))
    expected_rows = derived_rows(stages, claimable)
    recorded = {row.get("name"): row for row in artifact["derived"]}
    # Every published row, in every artifact: a run's artifact is the one the
    # workflow uploads and the one a reader opens, so a row missing from it is a
    # number published nowhere, not a row an older recorder did not write. The page
    # is only rendered from the committed artifact, which is why this used to be
    # checked there alone — the artifact that gates the run went unchecked.
    if sorted(recorded) != sorted(DERIVED_ROWS):
        raise NoSubject("the artifact's derived rows are %r, not %r" % (sorted(recorded), sorted(DERIVED_ROWS)))
    for expected in expected_rows:
        row = recorded[expected["name"]]
        # A wall row is compared at the precision it records. The committed
        # artifact must record the millisecond's decimals, because whole
        # milliseconds round a sub-millisecond reading away to 0; a foreign
        # artifact that an older recorder wrote in whole milliseconds is checked
        # with that rounding, which is the only arithmetic it ever claimed.
        want = expected["value"]
        if expected["unit"] == "ms":
            if isinstance(row.get("value"), int) and not isinstance(row.get("value"), bool):
                if strict:
                    raise NoSubject(
                        "derived row %r records %r ms in whole milliseconds: the reading is lost"
                        % (expected["name"], row.get("value")))
                want = int(round(statistics.median(next(
                    stage["wall_ms"] for stage in stages if stage["stage"] == WALL_ROWS[expected["name"]]))))
        for key, value in (("value", want), ("within_spread", expected["within_spread"]),
                           ("unit", expected["unit"]), ("label", expected["label"]),
                           ("from", expected["from"])):
            if row.get(key) != value:
                raise NoSubject(
                    "derived row %r records %s %r, but its stages give %r"
                    % (expected["name"], key, row.get(key), value))

    recommendation = artifact.get("recommendation") or {}
    process = int(statistics.median(next(s for s in stages if s["stage"] == "process")["vm_hwm_kb"]))
    load_row = recorded.get(LOAD_ROW)
    whole_row = recorded.get(IN_PROCESS_EXPANSION_ROW)
    if load_row is None or whole_row is None:
        return artifact
    if recommendation.get("host_peak_kb") != process:
        raise NoSubject(
            "the recommendation quotes a host peak of %r kB, not the child stage's %d kB"
            % (recommendation.get("host_peak_kb"), process))
    # The two compiler-peak deltas are named for which half each one is: the
    # loading cost alone, and the whole in-process expansion the decision turns on.
    # An artifact recorded before the rename is still checked under its own names.
    loading_kb = recommendation.get(
        "compiler_peak_delta_loading_kb", recommendation.get("compiler_peak_delta_kb"))
    loading_spread = recommendation.get(
        "compiler_peak_delta_loading_within_spread", recommendation.get("compiler_peak_delta_within_spread"))
    if loading_kb != load_row["value"]:
        raise NoSubject(
            "the recommendation quotes a loading delta of %r kB, not the loading row's %r kB"
            % (loading_kb, load_row["value"]))
    if loading_spread != load_row["within_spread"]:
        raise NoSubject("the recommendation does not agree with the loading row about the spread")
    for suffix, row in (("one_expansion_kb", whole_row),
                        ("one_expansion_within_spread", whole_row)):
        key = "compiler_peak_delta_" + suffix
        legacy = ("in_process_" + suffix)
        if key not in recommendation and legacy not in recommendation:
            continue
        value = recommendation[key] if key in recommendation else recommendation[legacy]
        field = "within_spread" if suffix.endswith("within_spread") else "value"
        if value != row[field]:
            raise NoSubject(
                "the recommendation quotes %s %r, but the in-process expansion row gives %r"
                % (key, value, row[field]))
    return artifact


def load_artifact(path=ARTIFACT, strict=True):
    try:
        with open(path) as f:
            artifact = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("compiler/slice/macro-host-cost.json: %s" % e)
    if not isinstance(artifact, dict):
        raise NoSubject("compiler/slice/macro-host-cost.json is not a JSON object")
    try:
        return require_readings(artifact, strict=strict)
    except (AttributeError, KeyError, TypeError, ValueError) as e:
        # A structurally broken artifact is a missing subject, not a traceback: a
        # caller scripts `--check` against the documented exit codes and one JSON
        # object.
        raise NoSubject("the artifact is structurally broken: %s: %s" % (type(e).__name__, e))


def median(kind, stage, artifact):
    for row in artifact["stages"]:
        if row["stage"] == stage:
            values = row.get(kind) or []
            if not values:
                raise NoSubject("stage %r has no %s readings" % (stage, kind))
            return int(statistics.median(values))
    raise NoSubject("stage %r is missing from the artifact" % stage)


def derived_row(artifact, name):
    for row in artifact["derived"]:
        if row["name"] == name:
            return row
    raise NoSubject("derived row %r is missing" % name)


def spread(artifact):
    """The widest between-run spread of one *in-process* stage's peak, in kB.

    `VmHWM` is a peak the kernel may lower under reclaim and this host is busy, so a
    difference between two stages smaller than this is not a measurement: the block
    prints it as `≤ spread` rather than as a number it cannot defend. The spread is
    taken from the stages the deltas are between — `empty`, `load`, `expand`,
    `expand5`, all one process each — and never from the child-process stage, which
    is a different population and would bound nothing about them.
    """
    return max(
        max(row["vm_hwm_kb"]) - min(row["vm_hwm_kb"])
        for row in artifact["stages"] if row["stage"] in IN_PROCESS)


def claim_consequence(claimable):
    """The clause that follows the host's noise flags, in the flags' own terms."""
    if claimable:
        return "so the wall rows below are claimable deltas at this host's noise level."
    return "so these are resident-byte readings, not wall-time claims."


def reading(row):
    """A derived row as it prints: a value in its own precision, `≤` inside the spread."""
    if row["unit"] == "ms":
        text = "%.*f" % (WALL_DECIMALS, row["value"])
    else:
        text = "%d" % row["value"]
    if row.get("within_spread"):
        return "≤ " + text
    return text


def stage_label(stage):
    """What the stage table calls a stage, in the block's own words."""
    return PROCESS_STAGE_LABEL if stage == "process" else stage


def published_rows(artifact):
    """Every row the block publishes, by the first cell of the line it prints on.

    One list for the renderer, the check and the mutation sweep, so the three
    cannot disagree about which rows exist. A row that a change to `render()` stops
    writing is invisible to a check that only compares the block to what `render()`
    now returns — the page, regenerated by `--write`, loses it in the same edit —
    which is why the check holds the block to this list rather than to itself.
    """
    return ([stage_label(stage) for stage in STAGES]
            + [row["name"] for row in artifact["derived"]]
            + [PROCESS_ROW])


def render(artifact):
    """The block, character for character, from the artifact alone."""
    subject = artifact["subject"]
    host = artifact["host"]
    reps = artifact["reps"]
    noise = artifact["noise"]

    process = median("vm_hwm_kb", "process", artifact)
    # The child stage's peak is a raw median rather than a derived row, but it is
    # published beside them, so it prints through the same `reading` and cannot
    # spell a number in a precision or a bound of its own.
    process_row = {"value": process, "unit": "kB"}
    load_row = derived_row(artifact, LOAD_ROW)
    whole_row = derived_row(artifact, IN_PROCESS_EXPANSION_ROW)
    expansion_row = derived_row(artifact, EXPANSION_ROW)

    lines = []
    lines.append("### Hosting cost, measured on `%s`" % host["hostname"])
    lines.append("")
    prose = (
        "One `#[derive(Greeting)]` expansion of a proc-macro dylib built by rustc %s "
        "(`%s`, %d bytes); the host that expanded it is built by the same release, the "
        "one `compiler/rust-toolchain.toml` pins, because the bridge is version-locked. "
        "Each stage is a fresh process's peak resident set (`VmHWM`, kB): "
        "`empty` is the host binary with nothing loaded, `load` is it after opening the dylib, scanning its string table for the declarations symbol and `dlopen`ing it, "
        "`expand` and `expand5` are it after one and five expansions, and `process` is a child "
        "host answering one request over its pipe. Medians of %d runs each; `%s` reports "
        "`noise.level: %s` and `can_claim_differences: %s`, %s" % (
            host["host_rustc"], subject["fixture"], subject["dylib_bytes"], reps,
            host["hostname"], noise["level"], str(noise["claimable"]).lower(),
            claim_consequence(noise["claimable"])))
    # A machine whose default rustc *is* the pin built both sides with it, so the
    # sentence that separates the two releases would be false there.
    if host.get("ambient_rustc") and host["ambient_rustc"] != host["pin"]:
        prose += (
            " The machine's default rustc is %s; it built neither side of the bridge and is "
            "recorded only so the two releases are not confused." % host["ambient_rustc"])
    lines.extend(textwrap.wrap(prose, width=100))
    lines.append("")
    lines.append("| stage | VmHWM (kB) | VmRSS (kB) |")
    lines.append("|---|---:|---:|")
    for stage in STAGES:
        lines.append("| %s | %d | %d |" % (
            stage_label(stage), median("vm_hwm_kb", stage, artifact), median("vm_rss_kb", stage, artifact)))
    lines.append("")
    # The artifact records the spread and each row records whether it is inside
    # it, so the block cannot widen or narrow its own bound.
    spread_kb = artifact["spread_kb"]
    lines.append("| reading | value | unit | from |")
    lines.append("|---|---:|---|---|")
    for row in artifact["derived"]:
        lines.append("| %s | %s | %s | %s |" % (
            row["name"], reading(row), row["unit"], row["from"]))
    lines.append("| %s | %d | kB | `process` |" % (PROCESS_ROW, process))
    lines.append("")
    bounded = [row["name"] for row in artifact["derived"] if row["within_spread"]]
    if len(bounded) == 1:
        bounded_sentence = "That is why %s reads as a bound." % bounded[0]
    elif bounded:
        bounded_sentence = "That is why %s and %s read as bounds." % (
            ", ".join(bounded[:-1]), bounded[-1])
    else:
        bounded_sentence = "Every row here is larger than the spread, so none of them prints as a bound."
    lines.extend(textwrap.wrap(
        "A delta at or below the between-run spread prints as the spread with `≤` (the spread here is "
        "%d kB, taken from the four in-process stages — `empty`, `load`, `expand`, `expand5` — because "
        "they are the population those deltas are between; the child-process row is one population "
        "away and bounds nothing about them): the host reports `noise.level: %s`, and a difference "
        "smaller than the instrument's own spread is not a measurement. %s"
        % (spread_kb, noise["level"], bounded_sentence),
        width=100))
    lines.append("")
    # Every number this paragraph states goes through `reading`, the same one the
    # table prints: a row inside the spread is printed as `≤ spread` there, so a
    # sentence that printed its value raw would state a measurement the table had
    # already refused to make.
    if load_row["within_spread"]:
        choice = (
            "The choice is between two costs of different sizes and kinds. **in-process**, one "
            "expansion in a compiler-shaped process costs %s kB — loading the dylib and scanning "
            "its string table is bound by the spread (`%s kB`), and the expansion itself adds %s kB"
            " on top — and that total joins the compiler's peak, where a macro that aborts also "
            "takes the compiler down with it. **process**, the compiler's rows are untouched and a "
            "child host peaks at %s kB, with the compiler reading a coded refusal off the pipe when "
            "the child dies. The trade this build takes is isolation, and the second process's floor "
            "is the price, paid outside the peak the compiler is measured by."
            % (reading(whole_row), reading(load_row), reading(expansion_row), reading(process_row)))
    else:
        choice = (
            "The choice follows the two numbers it is a choice between. **in-process**, one "
            "expansion in a compiler-shaped process adds %s kB: %s kB to open and scan the dylib, "
            "plus %s kB for the expansion itself. That total — the *delta*, not this binary's "
            "absolute floor — is what joins the compiler's peak, and a macro that aborts takes the "
            "compiler with it. **process**, the compiler's rows are untouched and a child host peaks "
            "at %s kB, with the compiler reading a coded refusal off the pipe when the child dies. "
            "Paying a second process's floor, outside the peak the compiler is measured by, for a "
            "failure that also stays outside it, is the trade this build takes."
            % (reading(whole_row), reading(load_row), reading(expansion_row), reading(process_row)))
    lines.extend(textwrap.wrap(choice, width=100))
    lines.append("")
    return "\n".join(lines)


def read_page(path=PAGE):
    with open(path) as f:
        return f.read()


def check_page(page, artifact):
    """The block on the page is the block the artifact renders. Returns None or a reason."""
    begin = page.find(BEGIN)
    end = page.find(END)
    if begin < 0 or end < 0 or end < begin:
        return "the page carries no macro-host-cost block"
    current = page[begin + len(BEGIN):end].strip("\n")
    rendered = render(artifact).strip("\n")
    if current != rendered:
        return "the block does not re-derive from the artifact"
    # Two blocks that lost the same row agree with each other, so comparing the
    # page to the rendering cannot see a row the renderer stopped writing. The
    # block is held to the rows the artifact publishes instead: a page that lost
    # one is a page whose prose still points at a number that is no longer there.
    lines = rendered.splitlines()
    missing = [name for name in published_rows(artifact)
               if not any(line.startswith("| %s |" % name) for line in lines)]
    if missing:
        return "the block carries no row for %r" % (missing,)
    return None


def artifact_mutations(artifact):
    """The artifact with one published value changed, one mutation at a time.

    The block is rendered from the artifact, so a renderer that ignores a field
    (or a page that stopped re-deriving) passes every text mutation. These change
    the artifact itself — each stage's readings, each derived value and its
    within-spread flag, the recorded spread, and the two noise strings — and the
    page must fail the check against every one of them.
    """
    for index, stage in enumerate(artifact["stages"]):
        for key in ("vm_hwm_kb", "vm_rss_kb"):
            copy = json.loads(json.dumps(artifact))
            copy["stages"][index][key] = [value + 1000 for value in copy["stages"][index][key]]
            yield "stage %s %s +1000" % (stage["stage"], key), copy
    for index, row in enumerate(artifact["derived"]):
        copy = json.loads(json.dumps(artifact))
        copy["derived"][index]["value"] = row["value"] + 1
        yield "derived %r +1" % row["name"], copy
        copy = json.loads(json.dumps(artifact))
        copy["derived"][index]["within_spread"] = not row["within_spread"]
        yield "derived %r within_spread flipped" % row["name"], copy
    copy = json.loads(json.dumps(artifact))
    copy["spread_kb"] = artifact["spread_kb"] + 1
    yield "spread_kb +1", copy
    for key in ("host_peak_kb", "compiler_peak_delta_loading_kb", "compiler_peak_delta_one_expansion_kb"):
        copy = json.loads(json.dumps(artifact))
        copy["recommendation"][key] = copy["recommendation"][key] + 1
        yield "recommendation %s +1" % key, copy
    copy = json.loads(json.dumps(artifact))
    copy["reps"] = copy["reps"] + 1
    yield "reps +1", copy
    copy = json.loads(json.dumps(artifact))
    copy["subject"]["built_by_rustc"] = "1.0.0"
    yield "subject.built_by_rustc off the pin", copy
    for key in ("pin", "host_rustc"):
        copy = json.loads(json.dumps(artifact))
        copy["host"][key] = "1.0.0"
        yield "host.%s off the pin" % key, copy
    for index, stage in enumerate(artifact["stages"]):
        if "rustc" not in stage:
            continue
        copy = json.loads(json.dumps(artifact))
        copy["stages"][index]["rustc"] = "1.0.0"
        yield "stage %s rustc off the pin" % stage["stage"], copy
    # The run record, which the block cannot render (the committed reading has no
    # `ci` object): a mutation of it is caught by the loader or not at all.
    copy = json.loads(json.dumps(artifact))
    if isinstance(copy.get("ci"), dict):
        copy["ci"]["run_id"] = ""
        yield "ci.run_id blanked", copy
    else:
        copy["ci"] = {"head_sha": "0" * 40, "repository": "kridaydave/bustycom"}
        yield "ci naming no run id", copy
    for key in ("compiler_peak_delta_loading_within_spread",
                "compiler_peak_delta_one_expansion_within_spread"):
        if key not in artifact.get("recommendation", {}):
            continue
        copy = json.loads(json.dumps(artifact))
        value = copy["recommendation"][key]
        copy["recommendation"][key] = (not value) if isinstance(value, bool) else value + 1
        yield "recommendation %s changed" % key, copy
    # The noise mutations go to the *other* value, never to a constant: on a quiet
    # artifact `noise.level = "quiet"` is a no-op, and a mutation that changes
    # nothing cannot be caught, which is how `--mutate` came to fail on exactly the
    # recording path it exists to gate.
    copy = json.loads(json.dumps(artifact))
    copy["noise"]["level"] = "busy" if artifact["noise"]["level"] == "quiet" else "quiet"
    yield "noise.level %s" % copy["noise"]["level"], copy
    copy = json.loads(json.dumps(artifact))
    copy["noise"]["claimable"] = not artifact["noise"]["claimable"]
    yield "noise.claimable flipped", copy
    # ... and the wall rows that repeat the flag in their label and basis.
    copy = json.loads(json.dumps(artifact))
    for row in copy["derived"]:
        if row.get("unit") == "ms":
            row["label"] = wall_label(not artifact["noise"]["claimable"])
            row["from"] = row["from"].replace(
                wall_basis(artifact["noise"]["claimable"]), wall_basis(not artifact["noise"]["claimable"]))
    yield "the wall rows relabelled for the other noise", copy


def mutate(artifact, page=None):
    """Edit one published thing at a time and require the check to catch it.

    Three populations: a number in the rendered block (something the renderer
    wrote), a value in the artifact the block is rendered from (something the
    renderer read), and a *row* deleted from the block (something the renderer
    stopped publishing). The second is what a renderer that ignores a field fails,
    and the third is what a renderer that ignores a row fails: every mutation above
    edits a number that is still there, so none of them could see a row go missing.
    """
    page = read_page() if page is None else page
    rendered = render(artifact)
    text_tried = 0
    text_caught = 0
    problems = []
    begin = page.find(BEGIN)
    end = page.find(END)
    for match in re.finditer(r"(?<![\w.])\d+(?![\w.])", rendered):
        value = int(match.group(0))
        edited_rendered = rendered[:match.start()] + str(value + 1) + rendered[match.end():]
        edited_page = page[:begin + len(BEGIN)] + "\n" + edited_rendered + "\n" + page[end:]
        text_tried += 1
        if check_page(edited_page, artifact) is not None:
            text_caught += 1
        else:
            problems.append("a mutation of %r passed" % match.group(0))
    removals_tried = 0
    removals_caught = 0
    for name in published_rows(artifact):
        removals_tried += 1
        lines = rendered.splitlines()
        index = next((i for i, line in enumerate(lines) if line.startswith("| %s |" % name)), None)
        if index is None:
            problems.append("the block publishes no row for %r" % name)
            continue
        removed = "\n".join(lines[:index] + lines[index + 1:])
        edited_page = page[:begin + len(BEGIN)] + "\n" + removed + "\n" + page[end:]
        if check_page(edited_page, artifact) is not None:
            removals_caught += 1
        else:
            problems.append("a mutation that removed the row %r passed" % name)
    artifact_tried = 0
    artifact_caught = 0
    for label, mutated in artifact_mutations(artifact):
        artifact_tried += 1
        try:
            require_readings(mutated)
        except NoSubject:
            # The loader recomputed the arithmetic and refused the mutated artifact:
            # caught, and the gate that caught it is the one that also gates a
            # hand-edited cell.
            artifact_caught += 1
            continue
        if check_page(page, mutated) is not None:
            artifact_caught += 1
        else:
            problems.append("a mutation of the artifact (%s) left the page passing" % label)
    return {
        "tried": text_tried + artifact_tried + removals_tried,
        "caught": text_caught + artifact_caught + removals_caught,
        "text_tried": text_tried,
        "text_caught": text_caught,
        "row_removals_tried": removals_tried,
        "row_removals_caught": removals_caught,
        "artifact_tried": artifact_tried,
        "artifact_caught": artifact_caught,
        "problems": problems,
    }


def run(command, **kwargs):
    return subprocess.run(command, capture_output=True, text=True, **kwargs)


def build_host():
    build = run(["cargo", "build", "--quiet", "-p", "busty-macro-host"], cwd=WORKSPACE)
    if build.returncode != 0:
        raise SystemExit("building busty-macro-host failed:\n%s" % (build.stdout + build.stderr))
    if not os.path.isfile(HOST):
        raise SystemExit("the host binary is not at %s after a build" % HOST)


def rustc_for(pin):
    """The rustc that builds both sides of the bridge.

    A dylib and a host built by different generations do not share the server
    protocol, so the fixture is built by the pinned release explicitly rather than
    by whatever `rustc` resolves to outside `compiler/`.
    """
    if shutil.which("rustup"):
        return ["rustup", "run", pin, "rustc"]
    return [os.environ.get("RUSTC", "rustc")]


def rustc_release(pin):
    done = run(rustc_for(pin) + ["-vV"])
    if done.returncode != 0:
        raise SystemExit("`rustc -vV` failed:\n%s" % (done.stdout + done.stderr))
    for line in done.stdout.splitlines():
        if line.startswith("release: "):
            return line[len("release: "):].strip()
    raise SystemExit("`rustc -vV` printed no release")


def build_fixture(directory, pin):
    out = os.path.join(directory, "libhello_derive.so")
    build = run(rustc_for(pin) + [
        "--edition=2024", "--crate-type=proc-macro",
        "--crate-name=hello_derive", "--extern", "proc_macro", FIXTURE, "-o", out,
    ], env=dict(os.environ, RUSTC_BOOTSTRAP="hello_derive"))
    if build.returncode != 0 or not os.path.isfile(out):
        raise SystemExit("building the fixture derive failed:\n%s" % (build.stdout + build.stderr))
    return out


def stage_reading(stage, dylib, reps):
    readings = []
    rss = []
    wall = []
    for _ in range(reps):
        command = [HOST, "measure", "--stage", stage]
        if stage != "empty":
            command += ["--dylib", dylib]
        done = run(command)
        if done.returncode != 0:
            raise SystemExit("stage %s failed:\n%s" % (stage, done.stdout + done.stderr))
        row = json.loads(done.stdout)
        if row["vm_hwm_kb"] <= 0:
            raise SystemExit("stage %s reported no peak resident set" % stage)
        # `measure` exits non-zero for a stage that did not do its work, so a
        # reading here that expanded fewer times than its name claims is a defect
        # in the host rather than in the measurement; refuse it either way.
        if row.get("expansions") != EXPECTED_EXPANSIONS[stage] or row.get("error"):
            raise SystemExit(
                "stage %s expanded %r time(s) and reported %r: not the work it names"
                % (stage, row.get("expansions"), row.get("error")))
        readings.append(row["vm_hwm_kb"])
        rss.append(row["vm_rss_kb"])
        wall.append(row["wall_ns"] / 1e6)
    return {"stage": stage, "vm_hwm_kb": readings, "vm_rss_kb": rss, "wall_ms": wall,
            "expansions": EXPECTED_EXPANSIONS[stage], "error": None, "rustc": row.get("rustc")}


def host_identity():
    """The release identifier the host names for itself, exactly as it prints it.

    Every request carries it and the host compares it before it opens a dylib, so
    the measurement asks the binary rather than writing the string down a second
    time: a generator that composed its own would go on measuring a host it had
    stopped agreeing with.
    """
    done = run([HOST, "--version"])
    identity = done.stdout.strip()
    if done.returncode != 0 or not identity:
        raise SystemExit("`%s --version` named no release: %r" % (HOST, done.stdout + done.stderr))
    return identity


def process_reading(dylib, reps):
    """A child host, one request over its pipe, the peak it reports for itself."""
    identity = host_identity()
    readings = []
    rss = []
    wall = []
    for _ in range(reps):
        import time
        started = time.monotonic()
        child = subprocess.Popen(
            [HOST, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, text=True,
        )
        request = {"seq": 0, "protocol": identity, "op": "derive", "dylib": dylib, "kind": "derive",
                   "name": "Greeting", "input": "struct Greeter;"}
        answer, _ = child.communicate(json.dumps(request) + "\n")
        wall.append((time.monotonic() - started) * 1e3)
        # The answer is what follows the record separator on the line carrying this
        # request's id, whatever else the expansion printed on the same pipe — a
        # macro's half-written line ends up before the separator, not inside it.
        row = None
        for line in answer.splitlines():
            payload = line.rsplit(RECORD_SEPARATOR, 1)[-1]
            if '"seq":0' not in payload:
                continue
            try:
                row = json.loads(payload)
            except ValueError:
                continue
        if not row or not row.get("ok") or not row.get("peak_vm_hwm_kb"):
            raise SystemExit("the host refused the process measurement: %r" % (row or answer))
        readings.append(row["peak_vm_hwm_kb"])
        rss.append(row.get("vm_rss_kb") or row["peak_vm_hwm_kb"])
    return {"stage": "process", "vm_hwm_kb": readings, "vm_rss_kb": rss, "wall_ms": wall,
            "expansions": EXPECTED_EXPANSIONS["process"], "error": None}


def doctor():
    done = run(["./busty", "doctor"], cwd=ROOT)
    if done.returncode != 0:
        raise SystemExit("`./busty doctor` failed:\n%s" % (done.stdout + done.stderr))
    return json.loads(done.stdout)


def ci_provenance():
    """What the environment says about the run that produced a reading, or `None`.

    A reading taken on the device has no run behind it; one taken by the workflow
    does, and the artifact should carry it so a reader can open the run rather than
    take the file's word for which commit it measured. On a `pull_request` event
    `GITHUB_SHA` names the merge commit the run built, not the head it measured, so
    the workflow passes the head in `BUSTY_HEAD_SHA` and that wins when present.
    Recorded only when the environment provides all three — a partial record is
    provenance with a hole.
    """
    fields = {
        "head_sha": (os.environ.get("BUSTY_HEAD_SHA") or
                     os.environ.get("GITHUB_SHA", "")).strip(),
        "run_id": os.environ.get("GITHUB_RUN_ID", "").strip(),
        "repository": os.environ.get("GITHUB_REPOSITORY", "").strip(),
    }
    if not all(fields.values()):
        return None
    return fields


def measure(reps=REPS):
    pin = pinned_toolchain()
    build_host()
    with tempfile.TemporaryDirectory(prefix="macro-host-cost-") as scratch:
        dylib = build_fixture(scratch, pin)
        fixture_rustc = rustc_release(pin)
        if fixture_rustc != pin:
            raise SystemExit(
                "the fixture dylib was built by rustc %r, not by the pinned %r: the two sides of the "
                "bridge would not share a protocol" % (fixture_rustc, pin))
        stages = [stage_reading(stage, dylib, reps) for stage in ["empty", "load", "expand", "expand5"]]
        stages.append(process_reading(dylib, reps))
        host_rustc = stages[0].get("rustc")
        if host_rustc != pin:
            raise SystemExit(
                "the host was built by rustc %r but compiler/rust-toolchain.toml pins %r: "
                "the bridge is version-locked, so this is not the protocol being measured"
                % (host_rustc, pin))
        # One binary answered every stage, so every stage names the release that
        # built it — the child-process stage included. A refused pin here refuses
        # the write: an artifact that would only fail a later `--check` is not one
        # to leave on disk.
        for stage in stages:
            if stage.get("rustc") not in (None, host_rustc):
                raise SystemExit(
                    "stage %r was served by a host built by rustc %r, not %r"
                    % (stage["stage"], stage["rustc"], host_rustc))
            stage["rustc"] = host_rustc
        fixture_bytes = os.path.getsize(dylib)
        with open(FIXTURE, "rb") as f:
            fixture_sha = hashlib.sha256(f.read()).hexdigest()

    # The rows themselves come from one function the check recomputes with, so a
    # hand-edited cell is a disagreement and not a value. Rounded, not truncated: a
    # 4.6 ms median printed as 4 ms is a number the measurement did not produce.
    # The host's noise decides whether a wall row is claimable, so it is read
    # before the rows are written and a host that cannot say is refused: a
    # measured artifact that a later `--check` would refuse is not one to leave on
    # disk.
    info = doctor()
    host = info.get("host", {})
    noise = info.get("noise", {})
    if not isinstance(noise.get("claimable"), bool) or noise.get("level") not in ("quiet", "busy"):
        raise SystemExit(
            "`./busty doctor` reported noise %r: a measurement that cannot say whether its wall "
            "readings are claimable is not one to label" % (noise,))
    claimable = noise["claimable"]
    rows = derived_rows(stages, claimable)
    spread_kb = max(
        max(stage["vm_hwm_kb"]) - min(stage["vm_hwm_kb"])
        for stage in stages if stage["stage"] in IN_PROCESS)
    load_row = next(row for row in rows if row["name"] == LOAD_ROW)
    whole_row = next(row for row in rows if row["name"] == IN_PROCESS_EXPANSION_ROW)
    process = int(statistics.median(stages[4]["vm_hwm_kb"]))
    artifact = {
        "subject": {
            "what": "one `#[derive(Greeting)]` expansion of a rustc-built proc-macro dylib",
            "fixture": "compiler/slice/derive/src/lib.rs",
            "fixture_sha256": fixture_sha,
            "built_by_rustc": fixture_rustc,
            "dylib_bytes": fixture_bytes,
        },
        "host": {
            "hostname": host.get("hostname"),
            # The machine's default rustc, which built neither side of the bridge.
            # It is here so a reader can see which release the runs did not use; it
            # is not the pin and no check compares it.
            "ambient_rustc": host.get("rustc"),
            "pin": pin,
            "host_rustc": host_rustc,
            "kernel": host.get("kernel"),
            "units": "kB; VmHWM and VmRSS from /proc/self/status",
        },
        "noise": {"level": noise["level"], "claimable": claimable},
        "reps": reps,
        "stages": stages,
        "spread_kb": spread_kb,
        "spread_basis": SPREAD_BASIS,
        "derived": rows,
        "recommendation": {
            "transport": "process",
            "host_peak_kb": process,
            # The loading half on its own: opening and scanning the dylib.
            "compiler_peak_delta_loading_kb": load_row["value"],
            "compiler_peak_delta_loading_within_spread": load_row["within_spread"],
            # What in-process hosting would add to the compiler's peak for one
            # expansion: loading plus the expansion, not the loading alone.
            "compiler_peak_delta_one_expansion_kb": whole_row["value"],
            "compiler_peak_delta_one_expansion_within_spread": whole_row["within_spread"],
        },
    }
    # A reading the workflow took names the run that took it; a reading taken on the
    # device carries no `ci` object at all. `--check` admits both shapes and refuses
    # one that names only part of its run.
    provenance = ci_provenance()
    if provenance is not None:
        artifact["ci"] = provenance
    return artifact


def write_artifact(artifact, path=ARTIFACT):
    with open(path, "w") as f:
        json.dump(artifact, f, indent=2)
        f.write("\n")


def write_page(artifact, path=PAGE):
    page = read_page(path)
    begin = page.find(BEGIN)
    end = page.find(END)
    if begin < 0 or end < 0:
        raise SystemExit("the page carries no macro-host-cost block to replace")
    updated = page[:begin + len(BEGIN)] + "\n" + render(artifact) + "\n" + page[end:]
    with open(path, "w") as f:
        f.write(updated)


def main(argv=None):
    parser = argparse.ArgumentParser(
        prog="macro_host_cost.py",
        description="Measure the proc-macro hosting choice, and gate its published block.",
    )
    parser.add_argument("--measure", action="store_true", help="measure only, one JSON object on stdout")
    parser.add_argument("--write", action="store_true", help="measure, write the artifact, render the page")
    parser.add_argument("--check", action="store_true", help="the page re-derives from the artifact")
    parser.add_argument("--mutate", action="store_true", help="require every published number to be gated")
    parser.add_argument("--out", help="artifact path (default compiler/slice/macro-host-cost.json)")
    parser.add_argument("--reps", type=int, default=REPS)
    parser.add_argument("--text", action="store_true", help="human output")
    args = parser.parse_args(argv)

    def emit(out, renderer):
        if args.text:
            print(renderer(out))
        else:
            print(json.dumps(out, indent=2))

    try:
        if args.measure or args.write:
            artifact = measure(max(1, args.reps))
            if args.out:
                write_artifact(artifact, args.out)
            elif args.write:
                write_artifact(artifact, ARTIFACT)
            if args.write:
                write_page(artifact)
            emit(artifact, lambda a: render(a))
            return 0

        # The committed artifact is the one the page is rendered from, so it is held
        # to every published row. Any other path is what a CI run uploaded: it is
        # held to its own stages and the committed pin, and not to this page, which
        # is a reading of another host.
        committed = os.path.abspath(args.out or ARTIFACT) == os.path.abspath(ARTIFACT)
        if args.mutate and not committed:
            emit({"ok": False, "reason": "--mutate gates the committed page against the committed artifact; "
                                          "--out names another one"}, lambda d: "FAIL: %s" % d["reason"])
            return 2
        artifact = load_artifact(args.out or ARTIFACT, strict=committed)
        if not committed:
            emit({"ok": True, "artifact": args.out,
                  "page": "not compared: the page renders from the committed artifact"},
                 lambda d: "ok: %s re-derives from its own stages and the committed pin (the page is not compared)"
                 % d["artifact"])
            return 0
        page = read_page()
        reason = check_page(page, artifact)
        if reason:
            emit({"ok": False, "reason": reason}, lambda d: "FAIL: %s" % d["reason"])
            return 2
        if args.mutate:
            summary = mutate(artifact)
            ok = not summary["problems"] and summary["text_tried"] >= 10 and summary["artifact_tried"] >= 10
            emit({
                "ok": ok,
                "mutations_tried": summary["tried"],
                "mutations_caught": summary["caught"],
                "text_mutations_tried": summary["text_tried"],
                "text_mutations_caught": summary["text_caught"],
                "row_removals_tried": summary["row_removals_tried"],
                "row_removals_caught": summary["row_removals_caught"],
                "artifact_mutations_tried": summary["artifact_tried"],
                "artifact_mutations_caught": summary["artifact_caught"],
                "problems": summary["problems"],
            }, lambda d: "%d/%d mutations caught (%d/%d rendered text, %d/%d row removals, "
                        "%d/%d artifact values)%s" % (
                d["mutations_caught"], d["mutations_tried"],
                d["text_mutations_caught"], d["text_mutations_tried"],
                d["row_removals_caught"], d["row_removals_tried"],
                d["artifact_mutations_caught"], d["artifact_mutations_tried"],
                "" if d["ok"] else "\n" + "\n".join(d["problems"] or ["too few mutations to gate"])))
            return 0 if ok else 2
        emit({"ok": True}, lambda d: "ok: the block re-derives from the artifact")
        return 0
    except NoSubject as e:
        emit({"ok": False, "reason": str(e)}, lambda d: "FAIL: %s" % d["reason"])
        return 4


if __name__ == "__main__":
    sys.exit(main())
