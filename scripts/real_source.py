#!/usr/bin/env python3
"""Ingest real Rust source and the generated tiers, and report the arenas.

For each point -- a generated fixture tier, a crate under `bench/`, or a crate
read out of the local cargo registry cache -- this runs `flat_ingest` over the
crate's `src/` and collects one JSON object per point: the structural counts,
the per-arena bytes, the slope in bytes per line, and the body count per MLOC.

Nothing here compiles the crate being measured. The generated tiers come from
`scripts/gen_fixture.py`; real crates are read out of `~/.cargo/registry/src`
exactly where BUST-11 found them, with no manifest edit and no resolution,
because nothing is built. Anything that needs 100k+ real lines runs in CI.

  ./scripts/real_source.py --out memory/real
  ./scripts/real_source.py --tiers none --registry syn,serde_json --text

One JSON object on stdout, also written to `<out>/real-source.json`, plus a
Markdown summary at `<out>/summary.md`. Exit 0 when every requested point was
measured, 2 on a measurement error, 3 when the wall budget ran out, 4 when the
tier gate has no measured 1,000,000-line rung.

The budget is two results, never one boolean: `ok_real` is the real-crate fit at
1M lines and `ok_tier` is the tier ladder's denser shape, where the same rows are
over. The required `memory` job enforces `ok_real` with `--gate real`; the
tier gate is a step inside the same `memory` job: it enforces `ok_tier` with
`--gate tier` on the artifact that job just wrote, through `--regrade`, so the
tier verdict is the same arithmetic read a second time and not a second
measurement. It is a step rather than a job because a private repository on the
free plan has no branch protection, so a separate job could never be required.

A 1,000,000-line figure is a reading or it is named as a projection. A subset
that carries its own point measured at exactly that line count reports
`measured` rows on both bases (arena payload and arena reservation plus the
interning tables). Otherwise every figure past that subset's largest rung is
labelled `extrapolated`, the entry states its model and the largest measured
rung it was carried from, and it carries a backtest: the same model fitted on the
rungs below the largest one, predicting it, with the error printed beside the
fit. The tier gate does not compare an extrapolation with the budget: `--gate
tier` exits 4 (`indeterminate`) when the artifact has no 1,000,000-line tier
point, and the `memory` job fails on the tier step rather than passing on a
projection.
"""

import argparse
import glob
import json
import os
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CRATE = os.path.join(ROOT, "experiments", "flat-store")
BIN = os.path.join(CRATE, "target", "release", "flat_ingest")
REGISTRY_GLOB = os.path.expanduser("~/.cargo/registry/src/*/")

# The budget the month-3 gate is written against, from
# plans/rustc-memory-speed-plan.md: the type index is ~15-29 MB, so bodies,
# HIR and a lazy decoded-metadata index are what has to fit under it.
BUDGET_MB = 150.0
# `MB` in this script and in every report it writes is 10^6 bytes, the unit
# BUST-11's 63.2 MB libcore.rmeta is in. A MiB figure is 1.048576x smaller.
# BUST-11 measured libcore.rmeta at 63.2 MB on disk against a 2.9 MB rlib.
LIBCORE_RMETA_MB = 63.2
# A lazy index row per item: path hash (16 B) + a signature offset and length
# (8 B) + a definer row (8 B) + trait-ref list offset (8 B) + flags. Model.
LAZY_INDEX_ROW_BYTES = 48
# The HIR arena is a pair, not one number: `hir_len_bytes` is what its rows hold
# and `hir_capacity_bytes` what the allocator reserved for them. The gap is
# growth slack, and a row reserving a third more than it holds is an allocation
# policy reading, never an architecture one. The ceiling is what stopped a fit
# through three slack levels from being quoted as a shape no point ever reserved:
# a doubling vector reserved a power of two past every ladder count, which read
# 25.65% at 10k, 5.32% at 100k and 40.73% at 500k. The ingest now counts its HIR
# nodes before it pushes them and reserves the count, so every ladder point reads
# 0.00% against this same ceiling. The ceiling stays at 10%: it is the guard on
# the next allocator change and was never set to whatever the code does.
HIR_SLACK_CEILING_PCT = 10.0
# The keys the pair lands on in every point, read out of the ingest report's own
# `arenas.hir` block: the store counts both sides, so nothing here is modelled.
HIR_PAIR_KEYS = ("hir_len_bytes", "hir_capacity_bytes", "hir_slack_pct")
# C1's pack: the HIR row is kind + span {file, lo, width} + def, 13 bytes of
# fields and 16 once aligned, so the live cost of a node is exactly that width
# and anything above it is the slack the ceiling above bounds. The tier's scaled
# row at 1M lines was 113.53 MB committed before the pack and 90.82 after it, so
# 92.0 is the ceiling that bound held; with the arena reserving its node count
# the same row reads 52.21 MB, and 92.0 stays where it is rather than following
# the measurement down. A row above it means the pack did not land where the
# layout says it does.
HIR_ROW_BYTES_CEILING = 16.0
HIR_ARENA_MB_CEILING = 92.0
# BUST-11's measured multiplier: monomorphised layouts per declared type, 1.0
# (low) to 25.2 (the generic-position probe). Model, used only for the note.
INSTANTIATION_MULTIPLIER = (1.0, 25.2)


# The budget's rows, from plans/rustc-memory-speed-plan.md: bodies, HIR, the
# type index (types plus their argument slices, elements and interner), the
# trait/outlives predicates and their interner, the def/sig/impl index and its
# interners, and the fixed decoded-metadata term. The verdict is the sum of all
# six, so no row can be left out of the arithmetic.
# The HIR row's two shapes: `scaled` folds a path root into its expression, which
# is what rustc's HIR does and this prototype does not, and `unscaled` keeps every
# path as its own row. Only the scaled shape multiplies the arena; neither is a
# measured byte count for HIR, and every table says so on the row.
SHAPES = ("scaled", "unscaled")

BUDGET_ROWS = {
    # `scaled` is the HIR arena with one row per path removed, capacity x
    # (nodes - paths) / nodes: a model, never a measured byte count.
    "scaled": ("files_bytes", "body_arena_bytes", "hir_arena_bytes_scaled",
               "type_arena_bytes", "preds_bytes", "def_index_bytes", "strings_bytes"),
    # `unscaled` keeps every path as its own row, which is what this prototype
    # measures and therefore an upper bound on what rustc would hold.
    "unscaled": ("files_bytes", "body_arena_bytes", "hir_arena_bytes", "type_arena_bytes",
                 "preds_bytes", "def_index_bytes", "strings_bytes"),
}

# The seven budget rows, by the ingest's own arena names. `reserved` is what a
# row costs today: those arenas' capacity plus the hash tables that index them,
# which is the number every total so far has been quoted on. `live` is the
# payload those arenas hold. A row's interner is a hash index and has no payload
# counter, so a live row is its arenas only and is a lower bound; the pair says
# which side carries the index instead of pretending they partition the same way.
ROW_ARENAS = {
    "files_bytes": ("files",),
    "body_arena_bytes": ("bodies", "stmts", "locals", "scopes"),
    "hir_arena_bytes": ("hir",),
    "hir_arena_bytes_scaled": ("hir",),
    "type_arena_bytes": ("types", "arg_slices", "arg_elems"),
    "preds_bytes": ("preds",),
    "def_index_bytes": ("defs", "sigs", "impls"),
    "strings_bytes": ("strings",),
}
ROW_INTERNERS = {
    "type_arena_bytes": ("types", "args"),
    "preds_bytes": ("preds",),
    "def_index_bytes": ("defs", "sigs"),
    "strings_bytes": ("strings",),
}


def row_pair(point, row):
    """One budget row at one point as {"live", "reserved"} bytes, or None.

    Both sides are read out of the point's own `arenas` and `interners` blocks,
    with no model in between: the live side is the payload (`len_bytes`) the
    row's arenas hold and the reserved side is their `capacity_bytes` plus the
    interner estimate that indexes them. The HIR rows apply the same
    (nodes - paths) / nodes fold to both sides, in integers, exactly as the
    ingest computes its scaled row. A point without those blocks has no reading
    and returns None: a missing row is never a zero.
    """
    arenas = point.get("arenas")
    interners = point.get("interners")
    if not isinstance(arenas, dict) or not isinstance(interners, dict):
        return None
    try:
        live = sum(int(arenas[name]["len_bytes"]) for name in ROW_ARENAS[row])
        reserved = sum(int(arenas[name]["capacity_bytes"]) for name in ROW_ARENAS[row])
        reserved += sum(int(interners[name]["estimate_bytes"])
                        for name in ROW_INTERNERS.get(row, ()))
    except (KeyError, TypeError, ValueError):
        return None
    if row == "hir_arena_bytes_scaled":
        nodes = value(point, "counts.nodes") or 0
        if not nodes:
            return None
        without = int(point.get("hir_nodes_without_paths") or 0)
        live = live * without // nodes
        reserved = reserved * without // nodes
    return {"live": live, "reserved": reserved}


def row_bytes(point, shape):
    """The seven budget rows for one shape at one point, or None if one is absent."""
    rows = {}
    for key in BUDGET_ROWS[shape]:
        pair = row_pair(point, key)
        if pair is None:
            return None
        rows[key] = pair
    return rows


def line_of(pairs):
    """Least squares with an intercept over (x, y): (slope, intercept), or None."""
    if len(pairs) < 2:
        return None
    n = float(len(pairs))
    sx = sum(x for x, _ in pairs)
    sy = sum(y for _, y in pairs)
    sxx = sum(x * x for x, _ in pairs)
    sxy = sum(x * y for x, y in pairs)
    denominator = n * sxx - sx * sx
    if denominator == 0:
        return None
    slope = (n * sxy - sx * sy) / denominator
    return slope, (sy - slope * sx) / n


def residual(predicted, measured):
    """One backtest reading: what the model said, what the rung measured, the error."""
    error = round(100.0 * (predicted - measured) / measured, 2) if measured else None
    return {"predicted_mb": round(predicted / 1_000_000.0, 2),
            "measured_mb": round(measured / 1_000_000.0, 2),
            "error_pct": error}


# The registry points, read from the bench crate's lockfile: the source label and
# the artifact file have to be the same version, so `rmeta` bytes are divided by
# the items of that crate and not of a neighbour the cache happens to hold.
REGISTRY_NAMES = ("anyhow", "serde", "serde_json", "regex-syntax", "regex-automata", "syn")
BENCH_LOCK = os.path.join(ROOT, "bench", "app", "Cargo.lock")


# Every key the driver reads out of one `flat_ingest` report. A report that stops
# emitting one fails here, named, instead of surfacing as a KeyError inside the
# arithmetic or, worse, as a row that quietly leaves a table.
REQUIRED_POINT_KEYS = (
    "lines", "bodies", "bodies_per_mloc",
    "body_arena_bytes", "body_bytes_per_line", "body_arena_bytes_per_body",
    "hir_arena_bytes", "hir_bytes_per_line", "hir_bytes_per_node",
    "hir_arena_bytes_scaled", "hir_bytes_per_line_scaled", "hir_bytes_per_node_scaled",
    "hir_nodes_without_paths",
    "type_arena_bytes", "type_bytes_per_line",
    "preds_bytes", "preds_bytes_per_line",
    "def_index_bytes", "def_index_bytes_per_line",
    "files_bytes", "files_bytes_per_line",
    "strings_bytes", "strings_bytes_per_line",
    "reserved_bytes", "reserved_bytes_per_line",
    "hir_len_bytes", "hir_capacity_bytes", "hir_slack_pct", "span_width_clamped",
    "reserved_by_row",
    "stmts_per_body", "locals_per_body", "scopes_per_body",
    "raw_fn_keywords", "raw_lets", "fn_keywords_attributed",
    "unattributed_fns", "unattributed_lets",
    "fn_keywords_reconcile", "let_keywords_reconcile",
)
# The store row the driver divides by, from the point's nested `store` object.
REQUIRED_STORE_KEYS = ("types",)


def validate_point(data, label):
    """Why this point cannot be read by the driver, or "" when it can."""
    for key in REQUIRED_POINT_KEYS:
        if key not in data:
            return f"{label}: the ingest report has no `{key}`"
    store = data.get("store")
    if not isinstance(store, dict):
        return f"{label}: the ingest report has no `store` object"
    for key in REQUIRED_STORE_KEYS:
        if key not in store:
            return f"{label}: the ingest report's `store` has no `{key}`"
    return ""


def hir_pair(data, label="this point"):
    """(pair, why) for the HIR row: live bytes, committed bytes, slack percent.

    Both byte counts are the store's own counters, carried through from the
    ingest's `arenas.hir` block: `len_bytes` is what the rows hold and
    `capacity_bytes` what the allocator reserved. The percentage is the only
    arithmetic here, and it is committed-relative because the reservation is
    what a process actually pays for. A point that carries no block cannot emit
    the pair, and a missing pair is a failed measurement, never a zero.
    """
    arenas = data.get("arenas")
    hir = arenas.get("hir") if isinstance(arenas, dict) else None
    if not isinstance(hir, dict):
        return None, (f"{label}: the ingest report carries no `arenas.hir` block, so the "
                      f"HIR row's live and committed bytes cannot be read")
    try:
        live = int(hir["len_bytes"])
        committed = int(hir["capacity_bytes"])
    except (KeyError, TypeError, ValueError):
        return None, (f"{label}: `arenas.hir` carries no len_bytes/capacity_bytes pair, so "
                      f"the HIR row has no live and committed reading")
    slack = round(100.0 * (committed - live) / committed, 2) if committed else 0.0
    return {"hir_len_bytes": live, "hir_capacity_bytes": committed, "hir_slack_pct": slack}, ""


def build(timeout):
    """Build the ingest binary once; it is the whole instrument."""
    done = subprocess.run(
        ["cargo", "build", "--release", "--bin", "flat_ingest",
         "--manifest-path", os.path.join(CRATE, "Cargo.toml")],
        cwd=ROOT, capture_output=True, text=True, timeout=timeout,
    )
    if done.returncode != 0:
        return {"error": "cargo build failed", "stderr": done.stderr[-2000:]}
    return {}


def run_point(root, timeout):
    """One JSON object from one source tree, or an error."""
    started = time.monotonic()
    try:
        done = subprocess.run([BIN, root], capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, f"{root}: ingest exceeded {timeout:g} s"
    if done.returncode != 0:
        return None, f"{root}: flat_ingest exit {done.returncode}: {done.stderr.strip()[:300]}"
    try:
        data = json.loads(done.stdout)
    except json.JSONDecodeError:
        return None, f"{root}: flat_ingest printed no JSON: {done.stdout[:200]}"
    if "error" in data:
        return None, f"{root}: {data['error']}"
    pair, why = hir_pair(data, root)
    if pair is None:
        return None, why
    data.update(pair)
    data["wall_ms"] = round((time.monotonic() - started) * 1000)
    return data, None


def version_key(version):
    """`0.8.12` -> (0, 8, 12): numeric order, not the lexicographic one."""
    return tuple(int(part) if part.isdigit() else 0 for part in version.split("."))


def registry_crate(name, version=None):
    """(entry, src) of a cached `name`, the newest version unless one is pinned.

    A pinned version must be the one present: `regex-syntax@0.8.12` that is not
    cached is a missing measurement, not a silent fall back to 0.8.11, because
    the point of the pin is that the artifact and the source are the same crate.
    """
    for base in glob.glob(REGISTRY_GLOB):
        if not os.path.isdir(base):
            continue
        matches = []
        for entry in os.listdir(base):
            stem, found = split_label(entry) if entry.count("-") else (entry, "")
            if stem == name and (version is None or found == version):
                matches.append((found, entry))
        for _version, entry in sorted(matches, key=lambda pair: version_key(pair[0]),
                                      reverse=True):
            src = os.path.join(base, entry, "src")
            if os.path.isdir(src):
                return entry, src
    return None, None


def lockfile_pins(path):
    """`name@version` for each registry crate the lockfile resolves, in name order.

    The pins are the versions the bench crate builds against, so a measurement
    cannot quietly read a different version of the same crate out of the cache.
    """
    try:
        with open(path) as f:
            text = f.read()
    except OSError:
        return []
    found = {}
    for block in text.split("[[package]]")[1:]:
        name = version = None
        source = ""
        for line in block.splitlines():
            key, _, value = line.partition(" = ")
            value = value.strip().strip('"')
            if key.strip() == "name":
                name = value
            elif key.strip() == "version":
                version = value
            elif key.strip() == "source":
                source = value
        if name and version and source.startswith("registry+"):
            found[name] = version
    return [f"{name}@{found[name]}" for name in REGISTRY_NAMES if name in found]


def points_for(args, log):
    """(kind, label, lines, source dir) for every point to measure."""
    points = []
    for tier in args.tier_list:
        if tier == "none":
            continue
        done = subprocess.run(
            [os.path.join(ROOT, "scripts", "gen_fixture.py"), "--tier", tier],
            cwd=ROOT, capture_output=True, text=True,
        )
        if done.returncode != 0:
            raise SystemExit(f"busty: gen_fixture --tier {tier} failed: {done.stderr[-400:]}")
        data = json.loads(done.stdout)
        points.append(("tier", tier, int(data["lines"]), data["dir"]))
    for crate in args.crate_list:
        src = os.path.join(ROOT, "bench", crate, "src")
        if not os.path.isdir(src):
            raise SystemExit(f"busty: no such bench crate: bench/{crate}")
        points.append(("bench", crate, None, src))
    for spec in args.registry_list:
        name, version = spec.split("@", 1) if "@" in spec else (spec, None)
        entry, src = registry_crate(name, version)
        if entry is None:
            wanted = spec if version else f"{name} (any version)"
            log(f"registry: {wanted} is not in the local cargo cache")
            points.append(("registry", spec, None, None))
            continue
        points.append(("registry", entry, None, src))
    return points


def value(point, key):
    """`key` out of one point, dotted keys descending into its objects."""
    head, _, tail = key.partition(".")
    found = point.get(head) if isinstance(point, dict) else None
    if tail:
        return value(found or {}, tail)
    return found


def slope(points, key):
    """Least-squares bytes per line over every point that has the key.

    A measured zero is an observation, not a missing one: a row that allocates
    nothing in a point (no predicates in a crate, say) belongs in the fit as the
    zero it is. Only a point that does not carry the key at all is left out.
    """
    return slope_of([(p["lines"], value(p, key)) for p in points
                     if p.get("lines") and value(p, key) is not None])


def slope_of(pairs):
    """Least squares over (x, y) pairs, or None when two are not there to fit."""
    if len(pairs) < 2:
        return None
    n = float(len(pairs))
    sx = sum(x for x, _ in pairs)
    sy = sum(y for _, y in pairs)
    sxx = sum(x * x for x, _ in pairs)
    sxy = sum(x * y for x, y in pairs)
    denominator = n * sxx - sx * sx
    if denominator == 0:
        return None
    return (n * sxy - sx * sy) / denominator


def median(values):
    values = sorted(v for v in values if v is not None)
    if not values:
        return None
    middle = len(values) // 2
    if len(values) % 2:
        return values[middle]
    return (values[middle - 1] + values[middle]) / 2.0


def split_label(label):
    """`regex-syntax-0.8.5` -> ("regex-syntax", "0.8.5"); a bare name keeps none."""
    parts = label.split("-")
    for index, part in enumerate(parts):
        if part[:1].isdigit():
            return "-".join(parts[:index]), "-".join(parts[index:])
    return label, ""


def artifact_name(path):
    """`libregex_syntax-1a2b3c4d.rmeta` -> "regex_syntax": the crate, underscored."""
    stem = os.path.basename(path)
    if stem.endswith(".rmeta"):
        stem = stem[: -len(".rmeta")]
    if stem.startswith("lib"):
        stem = stem[3:]
    return stem.rsplit("-", 1)[0] if "-" in stem else stem


def rmeta_measure(args, measured, log):
    """Bytes of decoded-metadata index, bounded by an on-disk measurement.

    The measurement that matters is `rmeta bytes on disk / items in the crate`,
    taken from real `.rmeta` files when a target directory holds them. When it
    does not, only the model is left: libcore's 63.2 MB against an assumed
    1-3 KB per item on disk.

    Cargo writes `libregex_syntax-<hash>.rmeta` for the crate a label calls
    `regex-syntax-0.8.5`, so both sides are normalized to underscored crate
    names before they are paired; a name with several artifacts keeps the
    largest and says how many it saw.
    """
    labels = {}
    for point in measured:
        name, version = split_label(point["label"])
        labels.setdefault(name.replace("-", "_"), []).append((point["label"], version))

    artifacts = {}
    for directory in args.rmeta_dirs:
        for path in sorted(glob.glob(os.path.join(directory, "**", "*.rmeta"), recursive=True)):
            size = os.path.getsize(path)
            if size < 4096:
                continue
            name = artifact_name(path)
            known = artifacts.get(name)
            if known is None or size > known["bytes"]:
                artifacts[name] = {"file": os.path.basename(path), "bytes": size,
                                   "candidates": 1 if known is None else known["candidates"] + 1}
            else:
                known["candidates"] += 1

    on_disk = []
    for name, artifact in sorted(artifacts.items()):
        matched = labels.get(name)
        if not matched:
            log(f"rmeta: {artifact['file']} pairs with no measured crate named {name}")
            continue
        for label, version in matched:
            items = next(m["counts"]["items"] for m in measured if m["label"] == label)
            if not items:
                continue
            on_disk.append({"file": artifact["file"], "label": label, "version": version,
                            "bytes": artifact["bytes"], "items": items,
                            "candidates": artifact["candidates"],
                            "bytes_per_item": round(artifact["bytes"] / items, 1)})
            log(f"rmeta: {artifact['file']} {artifact['bytes']} B over {items} items ({label})")
    measured_per_item = median([row["bytes_per_item"] for row in on_disk])
    libcore_bytes = LIBCORE_RMETA_MB * 1_000_000.0

    def basis(name, fraction):
        """One metadata basis: the index row over the per-item size it divides."""
        low = round(libcore_bytes * fraction[0])
        high = round(libcore_bytes * fraction[1])
        return {
            "index_bytes": [low, high],
            "index_mb": [round(low / 1_000_000.0, 2), round(high / 1_000_000.0, 2)],
            "resident_fraction": [round(fraction[0], 4), round(fraction[1], 4)],
            "per_item_bytes": round(LAZY_INDEX_ROW_BYTES / (fraction[0] or 1.0)),
        }

    # The model basis is always available: a 48 B lazy index row against a 1-3 KB
    # on-disk item. The measured basis needs a target dir. Both are kept, and the
    # verdict is quoted on each, so the number can never ride on one basis
    # silently.
    bases = {"model": basis("model", (LAZY_INDEX_ROW_BYTES / 3072.0,
                                      LAZY_INDEX_ROW_BYTES / 1024.0))}
    if measured_per_item:
        fraction = LAZY_INDEX_ROW_BYTES / measured_per_item
        bases["measured"] = basis("measured", (fraction, fraction))
        chosen, chosen_basis = bases["measured"], "measured"
    else:
        chosen, chosen_basis = bases["model"], "model"
        log("metadata: no target dir holds .rmeta, so only the model basis exists")
    return {
        "libcore_rmeta_mb": LIBCORE_RMETA_MB,
        "lazy_index_row_bytes": LAZY_INDEX_ROW_BYTES,
        "measured_on_disk": on_disk,
        "bytes_per_item_on_disk": measured_per_item,
        "bases": bases,
        "basis": chosen_basis,
        "index_bytes": chosen["index_bytes"],
        "index_mb": chosen["index_mb"],
        "resident_fraction": chosen["resident_fraction"],
        "note": ("a per-item lazy decode keeps an index row resident, not the "
                 "decoded item body; the model basis is 48 B over a 1-3 KB item "
                 "and the measured basis is the on-disk per-item size, present "
                 "only where a target dir holds .rmeta"),
    }


# The per-unit rows: key, label, and whether the value is a pooled least-squares
# fit (which multiplies to its own B/line row) or a median over the points (which
# does not, and is never quoted as if it did).
PER_UNIT_ROWS = (
    ("bodies_per_mloc_pooled", "bodies per MLOC", "pooled fit"),
    ("bodies_per_mloc", "bodies per MLOC", "median"),
    ("body_arena_bytes_per_body_pooled", "body B/body", "pooled fit"),
    ("body_arena_bytes_per_body", "body B/body", "median"),
    ("hir_bytes_per_node", "HIR B/node, path per row", "median"),
    ("hir_bytes_per_node_scaled",
     "HIR B/node, scaled (capacity x (nodes - paths) / nodes)", "median"),
    ("stmts_per_body", "statements per body", "median"),
    ("locals_per_body", "locals per body", "median"),
    ("scopes_per_body", "scopes per body", "median"),
    ("types_per_mloc", "types per MLOC", "median"),
    ("type_arena_bytes_per_type", "type row B/type", "median"),
)


def summary_markdown(payload):
    """The artifact: every row, both gates, and a verdict that names its basis."""
    lines = ["### real-source arenas", ""]
    if payload.get("error"):
        lines.append(f"**error** {payload['error']}")
        return "\n".join(lines) + "\n"
    body = payload.get("bodies_per_mloc")
    lines.append(f"bodies per MLOC: {'-' if body is None else format(body, '.0f')}")
    lines.append("")
    lines.append("| point | kind | lines | bodies | bodies/MLOC | body B/line | HIR B/line "
                 "| HIR scaled B/line | type B/line | preds B/line | defs B/line "
                 "| strings B/line | reserved B/line | fn/raw + outside | rss KB |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for point in payload["points"]:
        lines.append(
            "| {label} | {kind} | {lines:,} | {bodies:,} | {bodies_per_mloc:.0f} | "
            "{body_bytes_per_line:.2f} | {hir_bytes_per_line:.2f} | "
            "{hir_bytes_per_line_scaled:.2f} | "
            "{type_bytes_per_line:.2f} | {preds_bytes_per_line:.2f} | "
            "{def_index_bytes_per_line:.2f} | {strings_bytes_per_line:.2f} | "
            "{reserved_bytes_per_line:.1f} | "
            "{attributed}/{raw} +{outside} | {rss} |".format(
                label=point["label"], kind=point["kind"], lines=point["lines"],
                bodies=point["bodies"], bodies_per_mloc=point["bodies_per_mloc"],
                body_bytes_per_line=point["body_bytes_per_line"],
                hir_bytes_per_line=point["hir_bytes_per_line"],
                hir_bytes_per_line_scaled=point.get("hir_bytes_per_line_scaled", 0.0),
                type_bytes_per_line=point["type_bytes_per_line"],
                preds_bytes_per_line=point["preds_bytes_per_line"],
                def_index_bytes_per_line=point["def_index_bytes_per_line"],
                strings_bytes_per_line=point["strings_bytes_per_line"],
                reserved_bytes_per_line=point["reserved_bytes_per_line"],
                attributed=point["fn_keywords_attributed"],
                raw=point["raw_fn_keywords"],
                outside=point["unattributed_fns"],
                rss=point.get("peak_rss_kb") or "-",
            )
        )
    slopes = payload.get("slope") or {}
    lines += ["", "| slope | bytes per line |", "|---|---:|"]
    for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_scaled",
                "type_arena_bytes", "preds_bytes", "def_index_bytes", "files_bytes",
                "strings_bytes", "reserved_bytes"):
        value = slopes.get(key)
        lines.append(f"| {key} | {'-' if value is None else format(value, '.3f')} |")
    verdict = payload.get("verdict") or {}
    per_unit = verdict.get("per_unit") or {}
    if per_unit:
        count = per_unit.get("points") or len(payload["points"])
        lines += ["", "| ratio | basis | value |", "|---|---|---:|"]
        for key, label, basis in PER_UNIT_ROWS:
            value = per_unit.get(key)
            digits = ",.0f" if key.endswith("mloc") else ".2f"
            lines.append(f"| {label} | {basis} over {count} points | "
                         f"{'-' if value is None else format(value, digits)} |")
        bodies_line = per_unit.get("bodies_per_mloc_pooled") or 0.0
        body_line = per_unit.get("body_arena_bytes_per_body_pooled") or 0.0
        if bodies_line and body_line:
            product = bodies_line * body_line / 1_000_000.0
            lines.append(f"| bodies/MLOC x B/body / 1e6 (both pooled) | identity | "
                         f"{product:.2f} B/line, row says "
                         f"{(slopes.get('body_arena_bytes') or 0.0):.2f} |")
    fits = verdict.get("fits") or {}
    lines += ["", "| gate | enforced by | result | verdict |", "|---|---|---|---|"]
    for name, jobs in (("real", "the required `memory` job (`--gate real`)"),
                       ("tier", "the tier step in the `memory` job (`--gate tier`)")):
        result = verdict.get("ok_real") if name == "real" else tier_result(verdict)
        lines.append(f"| {name} | {jobs} | "
                     f"{'-' if result is None else ('met' if result else 'missed')} | "
                     f"{verdict.get('labels', {}).get(name, 'no verdict')} |")
    slack_gate = verdict.get("hir_slack") or {}
    if slack_gate:
        result = slack_gate.get("ok")
        lines.append(f"| HIR slack <= {slack_gate.get('ceiling_pct', HIR_SLACK_CEILING_PCT):.0f}% "
                     f"| the tier step in the `memory` job (`--gate tier`) | "
                     f"{'-' if result is None else ('met' if result else 'missed')} | "
                     f"at every ladder point |")
    row_gates = verdict.get("hir_gates") or {}
    if row_gates:
        bytes_gate = row_gates.get("row_bytes") or {}
        arena_gate = row_gates.get("arena_mb") or {}
        for row in bytes_gate.get("points") or []:
            lines.append(f"| HIR row <= {bytes_gate.get('ceiling', HIR_ROW_BYTES_CEILING):.0f} B/node "
                         f"| the tier step in the `memory` job (`--gate tier`) | "
                         f"{'met' if row['ok'] else 'missed'}: "
                         f"{row['hir_bytes_per_node_live']:.2f} B/node live | {row['label']} |")
        arena_state = ("-" if arena_gate.get("ok") is None else
                       ("met" if arena_gate.get("ok") else "missed"))
        lines.append(f"| scaled HIR row <= {arena_gate.get('ceiling', HIR_ARENA_MB_CEILING):.0f} MB | "
                     f"the tier step in the `memory` job (`--gate tier`) | {arena_state}: "
                     f"{arena_gate.get('measured') if arena_gate.get('measured') is not None else '-'} MB "
                     f"committed at 1M | every ladder point |")
    lines += ["", "| fit | reading | HIR | metadata basis | metadata MB | total MB at 1M lines "
                  "| vs budget |", "|---|---|---|---|---:|---:|---:|"]
    for name in ("real", "tier"):
        for shape in SHAPES:
            for entry in fits.get(name, {}).get(shape) or []:
                delta = entry["total_mb"] - verdict["budget_mb"]
                lines.append(
                    f"| {name} ({entry['points']} points) | {_reading_label(entry)} | {shape} | "
                    f"{entry['basis']} | {entry['metadata_index_mb']:.2f} | "
                    f"{entry['total_mb']:.2f} | "
                    f"{'over by' if delta >= 0 else 'under by'} {abs(delta):.2f} |"
                )
    slack = verdict.get("hir_slack") or {}
    if slack.get("points"):
        lines += ["", f"| HIR row, ladder point | live B | committed B | slack % | "
                      f"ceiling {slack['ceiling_pct']:.0f}% |", "|---|---:|---:|---:|---|"]
        for row in slack["points"]:
            lines.append(f"| {row['label']} | {row['hir_len_bytes']:,} | "
                         f"{row['hir_capacity_bytes']:,} | {row['hir_slack_pct']:.2f} | "
                         f"{'met' if row['ok'] else '**missed**'} |")
        lines.append(f"The HIR row's slack ceiling is one row beside the budget, not a note: "
                     f"a ladder point above {slack['ceiling_pct']:.0f}% reserved bytes makes "
                     f"the row a reservation reading, so the tier gate is red on slack even "
                     f"when the fit clears the budget.")
    ladder = [point for point in payload.get("points") or [] if point.get("kind") == "tier"]
    rows_shown = [row for row in ladder if isinstance(row.get("reserved_by_row"), dict)]
    if rows_shown:
        lines += ["", "| rung | row | live B | reserved B | slack % |", "|---|---|---:|---:|---:|"]
        for point in rows_shown:
            for name, row in point["reserved_by_row"].items():
                live = int(row.get("len_bytes") or 0)
                reserved = int(row.get("reserved_bytes") or 0)
                pct = 100.0 * (reserved - live) / reserved if reserved else 0.0
                lines.append(f"| {point['label']} | {name} | {live:,} | {reserved:,} | "
                             f"{pct:.2f} |")
        lines.append("The rows whose arena the ingest reserves to its counted row count read "
                     "0.00%: files, body arenas, HIR and predicates. The type, def-index and "
                     "string rows are interned, so their reservation is a hash table's capacity "
                     "and their row count is only known after interning; their slack is printed "
                     "here rather than quoted as a shape.")
    tier_scaled = (fits.get("tier") or {}).get("scaled") or []
    if tier_scaled:
        entry = tier_scaled[0]
        lines.append(f"The tier's scaled HIR row at 1M lines is "
                     f"**{entry.get('hir_committed_mb') or 0:.2f} MB committed** (capacity) "
                     f"against **{entry.get('hir_live_mb') or 0:.2f} MB live** from the same "
                     f"fit: the pair is what the row is, and only the committed half is what "
                     f"the tier's total spends.")
    points = payload.get("points") or []
    if points:
        widest = max((point.get("files") or 0) for point in points)
        clamped = sum(point.get("span_width_clamped") or 0 for point in points)
        lines.append(f"Escape rows: the packed span addresses {u16_files():,} files and the widest "
                     f"point measured {widest:,}; a span wider than {u16_files():,} B is clamped, "
                     f"and {clamped} row(s) were clamped across {len(points)} points.")
    lines += ["", f"**{verdict.get('label', 'no verdict')}**."]
    for shape in SHAPES:
        for entry in (fits.get("real") or {}).get(shape) or []:
            arith = " + ".join(
                f"{entry['per_arena_mb'].get(key) or 0:.2f}" for key in BUDGET_ROWS[shape]
            )
            lines.append(f"- real fit, {shape} HIR, {entry['basis']} metadata basis: ({arith}) "
                         f"x 1M / 1e6 + {entry['metadata_index_mb']:.2f} metadata = "
                         f"**{entry['total_mb']:.2f} MB**, {entry['drives']} drives "
                         f"{entry['drives_share']:.0%}")
    for line in verdict.get("reasons") or []:
        lines.append(f"- {line}")
    metadata = payload.get("metadata") or {}
    for name, entry in sorted((metadata.get("bases") or {}).items()):
        lines.append(f"- metadata basis {name}: {entry['index_mb'][0]:.2f}-"
                     f"{entry['index_mb'][1]:.2f} MB index at 1M lines, "
                     f"48 B row over {entry['per_item_bytes']:,} B/item on disk")
    for error in payload.get("failed") or []:
        lines.append(f"- **failed** {error}")
    missing = payload.get("missing") or []
    if missing:
        lines.append(f"- **missing** from the local cargo cache: {', '.join(missing)}")
    lines.append("")
    return "\n".join(lines)


def decide(measured, metadata, ceiling_mb):
    """The slopes, the fits, the per-unit ratios and both gates' verdicts.

    Every published number is re-derived here, from the points alone, so
    `--regrade` reads an artifact and recomputes it through the same arithmetic
    instead of a second measurement that would agree only by luck.
    """
    slopes = {
        key: slope(measured, key)
        for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_scaled",
                    "type_arena_bytes", "preds_bytes", "def_index_bytes", "files_bytes",
                    "strings_bytes", "reserved_bytes")
    }

    def fit(subset, key):
        """Least squares over the subset; a single point is its own per-line rate."""
        fitted = slope(subset, key)
        if fitted is None and len(subset) == 1:
            return subset[0][key] / subset[0]["lines"] if subset[0].get("lines") else None
        return fitted

    lines_at = 1_000_000
    bases = metadata.get("bases") or {}
    basis_names = [name for name in ("model", "measured") if name in bases]

    def row_keys(shape):
        return BUDGET_ROWS["scaled" if shape == "scaled" else "unscaled"]

    def fit_pairs(pairs):
        """Least squares over (x, y); a single point is its own per-line rate."""
        fitted = slope_of(pairs)
        if fitted is None and len(pairs) == 1:
            return pairs[0][1] / pairs[0][0] if pairs[0][0] else None
        return fitted

    def arena_rows(subset, shape):
        """Reserved bytes per row at 1M lines: the least-squares projection."""
        rows = {}
        for key in row_keys(shape):
            # A negative fit is noise around zero, not a negative byte count: a
            # row that the subset barely exercises reads as 0, never as a credit.
            rows[key] = max(fit(subset, key) or 0.0, 0.0) * lines_at
        return rows

    def live_rows(subset, shape):
        """Live bytes per row at 1M lines: the same fit on each row's payload.

        None when a point of the subset carries no per-arena block: the live
        side is then not readable for the whole series, and a row that silently
        left the fit would be a hole in the pair rather than a reading.
        """
        rows = {}
        for key in row_keys(shape):
            pairs = []
            for point in subset:
                pair = row_pair(point, key)
                if pair is None or not point.get("lines"):
                    return None
                pairs.append((point["lines"], pair["live"]))
            rows[key] = max(fit_pairs(pairs) or 0.0, 0.0) * lines_at
        return rows

    def rung_state(subset):
        """('measured'|'unmeasured'|'absent', point, why) at `lines_at` lines.

        A rung exists only when a point was measured at exactly that many lines
        and carries both bases' blocks. Anything else is unmeasured: a figure
        for that rung is then an extrapolation and is labelled as one.
        """
        if not subset:
            return "absent", None, "this run has no points in the subset"
        at = next((p for p in subset if p.get("lines") == lines_at), None)
        if at is None:
            largest = max(subset, key=lambda p: p["lines"])
            return ("unmeasured", None,
                    f"the largest measured rung is {largest['label']} at "
                    f"{largest['lines']:,} lines")
        if any(row_bytes(at, shape) is None for shape in SHAPES):
            return ("unmeasured", at,
                    f"the point {at['label']} at {at['lines']:,} lines carries no per-arena "
                    f"block, so neither basis can be read from it")
        return "measured", at, f"the point {at['label']} at {at['lines']:,} lines"

    def backtest(subset, hir_key, shape, basis_name):
        """Fit on the rungs below the largest, predict it, and keep the residual.

        The driver's model is a least-squares slope projected through the origin,
        so that is the model backtested; the intercept variant is printed beside
        it because a reader computing `y = mx + c` gets that number. The residual
        is quoted beside the fit, never instead of it, and a measured rung is
        backtested too so the fit can be seen against a rung it did not see.
        """
        if len(subset) < 3:
            return None
        largest = max(subset, key=lambda p: p["lines"])
        lower = [p for p in subset if p["lines"] < largest["lines"]]
        if len(lower) < 2:
            return None
        got = row_bytes(largest, shape)
        if got is None or any(row_pair(p, key) is None for p in lower for key in row_keys(shape)):
            return None
        meta = bases[basis_name]["index_bytes"][1]
        at = largest["lines"]
        out = {
            "fit_on": {"points": len(lower),
                       "lines": [min(p["lines"] for p in lower),
                                 max(p["lines"] for p in lower)]},
            "predict": {"label": largest["label"], "lines": at},
        }
        for name, intercept in (("through_origin", False), ("with_intercept", True)):
            predicted, predicted_live = {}, {}
            for key in row_keys(shape):
                for side, bucket in (("reserved", predicted), ("live", predicted_live)):
                    fitted = line_of([(p["lines"], row_pair(p, key)[side]) for p in lower])
                    bucket[key] = (0.0 if fitted is None else
                                   max(fitted[0] * at + (fitted[1] if intercept else 0.0), 0.0))
            out[name] = {
                "total_mb": residual(sum(predicted.values()) + meta,
                                     sum(got[k]["reserved"] for k in got) + meta),
                "hir_committed_mb": residual(predicted[hir_key], got[hir_key]["reserved"]),
                "hir_live_mb": residual(predicted_live[hir_key], got[hir_key]["live"]),
            }
        return out

    def project(subset, hir_key, basis_name, shape, at_rung=None):
        """One subset on one metadata basis and HIR shape: arena rows plus the term.

        When the subset carries its own point at `lines_at`, the rows are that
        point's measured bytes and the entry says `measured`. Otherwise the rows
        are a least-squares projection: the entry says `extrapolated`, names the
        model and the largest measured rung, and carries the backtest residual
        of the same model fitted without that rung.
        """
        meta = bases[basis_name]["index_bytes"][1]
        pairs = row_bytes(at_rung, shape) if at_rung is not None else None
        if pairs is not None:
            rows = {key: float(pair["reserved"]) for key, pair in pairs.items()}
            lives = {key: float(pair["live"]) for key, pair in pairs.items()}
            reading = "measured"
        else:
            rows = arena_rows(subset, shape)
            lives = live_rows(subset, shape)
            reading = "extrapolated"
        total = sum(rows.values()) + meta
        total_live = None if lives is None else sum(lives.values()) + meta
        driver = max(rows, key=rows.get)
        entry = {
            "shape": shape,
            "basis": basis_name,
            "points": len(subset),
            "reading": reading,
            "target_line": lines_at,
            "per_arena_mb": {key: round(value / 1_000_000.0, 2) for key, value in rows.items()},
            "per_arena_live_mb": (None if lives is None else
                                  {key: round(value / 1_000_000.0, 2)
                                   for key, value in lives.items()}),
            # The HIR row as the pair it is: the committed (capacity) bytes and
            # the live (held) bytes, from the same reading. 48 MB of the tier
            # is slack, not shape, and a single number cannot say that.
            "hir_committed_mb": round(rows[hir_key] / 1_000_000.0, 2),
            "hir_live_mb": (None if lives is None else
                            round(lives[hir_key] / 1_000_000.0, 2)),
            "metadata_index_mb": round(meta / 1_000_000.0, 2),
            "total_mb": round(total / 1_000_000.0, 2),
            "total_live_mb": None if total_live is None else round(total_live / 1_000_000.0, 2),
            "drives": driver,
            "drives_share": round(rows[driver] / total, 4) if total else 0.0,
            "row_bytes": (None if pairs is None else
                          {key: {"live_bytes": pair["live"],
                                 "reserved_bytes": pair["reserved"]}
                           for key, pair in pairs.items()}),
        }
        if pairs is not None:
            entry["measured_at"] = {"label": at_rung["label"], "lines": at_rung["lines"]}
            entry["model"] = None
        else:
            largest = max(subset, key=lambda p: p["lines"])
            entry["measured_at"] = {"largest_rung": {"label": largest["label"],
                                                     "lines": largest["lines"]}}
            entry["extrapolation_factor"] = round(lines_at / largest["lines"], 4)
            entry["model"] = (
                f"least-squares slope over {len(subset)} points at "
                f"{min(p['lines'] for p in subset):,}-{max(p['lines'] for p in subset):,} "
                f"lines projected through the origin (no intercept) to {lines_at:,} lines, "
                f"{entry['extrapolation_factor']:g}x the largest measured rung")
        entry["backtest"] = backtest(subset, hir_key, shape, basis_name)
        return entry

    real = [p for p in measured if p["kind"] in ("bench", "registry")]
    tier = [p for p in measured if p["kind"] == "tier"]
    fits = {}
    rungs = {}
    for name, subset in (("real", real), ("tier", tier)):
        if not subset:
            # No points, no fit: an empty subset is absent from the table rather
            # than projected as a row of zeros that reads like a measurement.
            continue
        state, at, why = rung_state(subset)
        rungs[name] = {"target_line": lines_at, "reading": state, "why": why}
        if state != "measured":
            rungs[name]["largest_measured"] = {
                "label": max(subset, key=lambda p: p["lines"])["label"],
                "lines": max(subset, key=lambda p: p["lines"])["lines"]}
        fits[name] = {
            "scaled": [project(subset, "hir_arena_bytes_scaled", b, "scaled", at)
                       for b in basis_names],
            "unscaled": [project(subset, "hir_arena_bytes", b, "unscaled", at)
                         for b in basis_names],
        }
    slope_bodies = slope(measured, "bodies")
    bodies_per_mloc_pooled = slope_bodies * 1_000_000.0 if slope_bodies else None
    body_bytes_per_body_pooled = None
    if slope_bodies and slopes["body_arena_bytes"] is not None:
        body_bytes_per_body_pooled = slopes["body_arena_bytes"] / slope_bodies
    bodies_per_mloc = median([p["bodies_per_mloc"] for p in measured])

    # The budget at 1M lines of real source is the verdict and the tier ladder is
    # the scale check that says the cost is per line. `ok_real` is the first and
    # `ok_tier` the second, on every HIR shape and every metadata basis, because
    # the basis alone can flip the verdict at tier shape and a number that names
    # no basis settles nothing.
    verdict = {
        "budget_mb": ceiling_mb,
        "at_line": lines_at,
        "unit": "MB is 10^6 bytes, the unit BUST-11's 63.2 MB libcore.rmeta is in",
        "bases": basis_names,
        "fits": fits,
        "bodies_per_mloc": bodies_per_mloc,
        "per_unit": {
            # Pooled ratios, so the row multiplies to its own slope: bodies/MLOC
            # x B/body / 1e6 is the body_arena_bytes B/line row, exactly. The
            # medians beside them are over points and multiply to nothing.
            "bodies_per_mloc_pooled": bodies_per_mloc_pooled,
            "bodies_per_mloc": bodies_per_mloc,
            "body_arena_bytes_per_body_pooled": body_bytes_per_body_pooled,
            "body_arena_bytes_per_body": median(
                [p["body_arena_bytes_per_body"] for p in measured]),
            "hir_bytes_per_node": median([p["hir_bytes_per_node"] for p in measured]),
            "hir_bytes_per_node_scaled": median(
                [p["hir_bytes_per_node_scaled"] for p in measured]),
            "stmts_per_body": median([p["stmts_per_body"] for p in measured]),
            "locals_per_body": median([p["locals_per_body"] for p in measured]),
            "scopes_per_body": median([p["scopes_per_body"] for p in measured]),
            "types_per_mloc": median([
                ratio_of(p["store"]["types"] * 1_000_000.0, p["lines"]) for p in measured
            ]),
            "type_arena_bytes_per_type": median([
                p["type_arena_bytes"] / p["store"]["types"] for p in measured if p["store"]["types"]
            ]),
            "points": len(measured),
        },
        "reasons": [],
    }
    real_scaled = fits["real"]["scaled"] if "real" in fits else []
    tier_scaled = fits["tier"]["scaled"] if "tier" in fits else []
    tier_unscaled = fits["tier"]["unscaled"] if "tier" in fits else []
    slack = hir_slack_rows(tier)
    verdict["hir_slack"] = {
        "ceiling_pct": HIR_SLACK_CEILING_PCT,
        "points": slack,
        # No ladder point, no slack verdict: an absent ladder is red at the gate,
        # never a pass on nothing.
        "ok": None if not slack else all(row["ok"] for row in slack),
    }
    verdict["ok_tier_slack"] = verdict["hir_slack"]["ok"]
    missed = [row for row in slack if not row["ok"]]
    if slack:
        each = ", ".join("{:.1f}% at {}".format(row["hir_slack_pct"], row["label"])
                         for row in slack)
        verdict["reasons"].append(
            f"the HIR row's slack is {each} against a {HIR_SLACK_CEILING_PCT:.0f}% ceiling: "
            + (f"missed at {', '.join(row['label'] for row in missed)}, so the row the tier fit "
               f"multiplies is a reservation and not the shape"
               if missed else "met at every ladder point")
        )
    row_points = []
    for point in tier:
        live = point.get("hir_len_bytes")
        nodes = value(point, "counts.nodes") or 0
        if live is None or not nodes:
            continue
        row_points.append({
            "label": point["label"],
            "nodes": nodes,
            "hir_bytes_per_node_live": round(live / nodes, 2),
            # Compared on the integers: the width is exact, and a float compare
            # at exactly 16.0 is the one comparison an equality gate gets wrong.
            "ok": live <= HIR_ROW_BYTES_CEILING * nodes,
        })
    arena_mb = tier_scaled[0]["per_arena_mb"].get("hir_arena_bytes_scaled") if tier_scaled else None
    verdict["hir_gates"] = {
        "row_bytes": {"ceiling": HIR_ROW_BYTES_CEILING, "points": row_points,
                      "ok": None if not row_points else all(row["ok"] for row in row_points)},
        "arena_mb": {"ceiling": HIR_ARENA_MB_CEILING, "measured": arena_mb,
                     "ok": None if arena_mb is None else arena_mb <= HIR_ARENA_MB_CEILING},
    }
    worst_tier = max(tier_unscaled, key=lambda entry: entry["total_mb"]) if tier_unscaled else None
    if worst_tier and tier_scaled:
        shape = "over" if worst_tier["total_mb"] >= ceiling_mb else "under"
        verdict["reasons"].append(
            f"the tier ladder at 1M lines is {tier_scaled[0]['total_mb']:.2f} MB scaled and "
            f"{worst_tier['total_mb']:.2f} MB with a path per row on the "
            f"{worst_tier['basis']} basis: {shape} the budget by "
            f"{abs(worst_tier['total_mb'] - ceiling_mb):.2f}, so the real-source "
            f"margin does not carry to the denser shape"
        )
    outside_fns = sum(p["unattributed_fns"] for p in measured)
    outside_lets = sum(p["unattributed_lets"] for p in measured)
    raw_fns = sum(p["raw_fn_keywords"] for p in measured)
    raw_lets = sum(p["raw_lets"] for p in measured)
    if outside_fns or outside_lets:
        verdict["unattributed"] = {
            "fns": outside_fns, "lets": outside_lets,
            "share": [round(outside_fns / raw_fns, 5) if raw_fns else 0.0,
                      round(outside_lets / raw_lets, 5) if raw_lets else 0.0],
            "points": sorted(p["label"] for p in measured
                             if p["unattributed_fns"] or p["unattributed_lets"]),
            "note": ("keywords in code that is neither an item, a body statement, a "
                     "macro, an attribute, a comment nor a literal: counted as a row, "
                     "not absorbed into the share"),
        }
        verdict["reasons"].append(
            f"keyword attribution leaves {outside_fns} `fn` and {outside_lets} `let` "
            f"occurrences outside every region the counter models "
            f"({outside_fns / raw_fns:.2%} and {outside_lets / raw_lets:.2%} of raw "
            f"keywords, on {', '.join(x for x in verdict['unattributed']['points'])}): "
            f"the construction is not yet identified, so the share rows are bounded "
            f"above and the reconcile flags it rather than passing"
        )
    body_bytes = (verdict["per_unit"]["body_arena_bytes_per_body_pooled"])
    if body_bytes:
        verdict["reasons"].append(
            f"body arenas reach the budget floor at "
            f"{ceiling_mb * 1_000_000.0 / body_bytes:.0f} bodies at the "
            f"pooled {body_bytes:.1f} B/body: a design has to beat that"
        )
    verdict["reasons"].append(
        "structural counts from real source, not the HIR rustc would build: macro bodies, "
        "cfg and type inference are invisible here"
    )
    if real_scaled:
        gauge = verdict["fits"]["real"]["scaled"][0]
        verdict.update({
            "total_mb": gauge["total_mb"],
            "basis": gauge["basis"],
            "drives": gauge["drives"],
            "drives_share": gauge["drives_share"],
            "per_arena_mb": gauge["per_arena_mb"],
            "metadata_index_mb": gauge["metadata_index_mb"],
            "unscaled_mb": fits["real"]["unscaled"][0]["total_mb"],
            "unscaled_per_arena_mb": fits["real"]["unscaled"][0]["per_arena_mb"],
        })
    verdict["claims"] = claims(measured, real, tier, verdict)
    verdict["rungs"] = rungs
    verdict["real_gate"] = ("measured" if rungs.get("real", {}).get("reading") == "measured"
                            else "extrapolated")
    # The tier gate is a measurement or it is nothing: a fit through the rungs
    # below 1M cannot say whether 1M fits, so the gate reports `indeterminate`
    # rather than an ok earned by an extrapolated number.
    verdict["tier_gate"] = {"measured": "measured",
                            "unmeasured": "indeterminate"}.get(
                                rungs.get("tier", {}).get("reading", "absent"), "absent")
    tier_rung = rungs.get("tier") or {}
    if tier_rung:
        if tier_rung["reading"] == "measured":
            verdict["reasons"].append(
                f"the tier's 1,000,000-line rung is measured ({tier_rung['why']}), so the tier "
                f"total is a byte count and the fit's backtest residual rides beside it"
            )
        else:
            verdict["reasons"].append(
                f"the tier's 1,000,000-line rung is UNMEASURED ({tier_rung['why']}): every "
                f"tier figure at 1,000,000 lines is an extrapolation labelled `extrapolated`, "
                f"and the tier gate is indeterminate"
            )
    if rungs.get("real", {}).get("reading") != "measured":
        verdict["reasons"].append(
            "the real-crate 1,000,000-line figure is extrapolated from crates of at most "
            f"{rungs.get('real', {}).get('largest_measured', {}).get('lines', 0):,} lines; the "
            f"fit's backtest residual says how far that model has missed before"
        )
    ok_real, ok_tier = gates(verdict)
    verdict["ok_real"], verdict["ok_tier"] = ok_real, ok_tier
    verdict["labels"] = {name: _label(verdict, name, lines_at)
                         for name in ("real", "tier")}
    return {"slope": slopes, "verdict": verdict, "bodies_per_mloc": bodies_per_mloc}


def claims(measured, real, tier, verdict):
    """Every per-unit figure the README publishes, from these points alone.

    Each figure carries its estimator: a `median` or a `range` is over the
    points of one subset, and a `pooled` value is a least-squares slope over
    them, which is the only kind that multiplies to a B/line row.
    """
    def per(subset, key, scale=1.0):
        values = [p[key] * scale for p in subset if p.get(key) is not None]
        if not values:
            return None
        return {"range": [min(values), max(values)], "median": median(values),
                "points": len(values)}

    def pooled(subset, numerator, denominator, scale=1.0):
        """A pooled ratio: the slope of the row over the slope of its unit count."""
        top, bottom = slope(subset, numerator), slope(subset, denominator)
        if not top or not bottom:
            return None
        return top / bottom * scale

    def nodes_per_line(subset):
        values = [p["counts"]["nodes"] / p["lines"] for p in subset if p.get("lines")]
        return {"range": [min(values), max(values)], "median": median(values),
                "points": len(values)} if values else None

    def path_share(subset):
        values = [p["counts"]["paths"] / p["counts"]["nodes"] for p in subset
                  if (p["counts"].get("nodes"))]
        return {"range": [min(values), max(values)], "median": median(values),
                "points": len(values)} if values else None

    def types_per_mloc(subset):
        values = [p["store"]["types"] / p["lines"] * 1_000_000.0 for p in subset
                  if p.get("lines")]
        return {"range": [min(values), max(values)], "median": median(values),
                "points": len(values)} if values else None

    def bytes_per_type(subset):
        values = [p["type_arena_bytes"] / p["store"]["types"] for p in subset
                  if p["store"].get("types")]
        return {"range": [min(values), max(values)], "median": median(values),
                "points": len(values)} if values else None

    out = {}
    for name, subset in (("real", real), ("tier", tier)):
        if not subset:
            continue
        out[name] = {
            "points": len(subset),
            "bodies_per_mloc": per(subset, "bodies_per_mloc"),
            "bodies_per_mloc_pooled": pooled(subset, "bodies", "lines", 1_000_000.0),
            "body_bytes_per_body": per(subset, "body_arena_bytes_per_body"),
            "body_bytes_per_body_pooled": pooled(subset, "body_arena_bytes", "bodies"),
            "stmts_per_body": per(subset, "stmts_per_body"),
            "hir_bytes_per_node": per(subset, "hir_bytes_per_node"),
            "hir_bytes_per_node_scaled": per(subset, "hir_bytes_per_node_scaled"),
            "nodes_per_line": nodes_per_line(subset),
            "path_share": path_share(subset),
            "types_per_mloc": types_per_mloc(subset),
            "types_per_mloc_pooled": pooled(subset, "store.types", "lines", 1_000_000.0),
            "type_bytes_per_type": bytes_per_type(subset),
            "type_bytes_per_type_pooled": pooled(subset, "type_arena_bytes", "store.types"),
        }
    return out


# One row's label, for the sentence naming what drives the total.
ROW_LABELS = {
    "files_bytes": "the file table",
    "body_arena_bytes": "the body arenas",
    "hir_arena_bytes_scaled": "the scaled HIR arena",
    "hir_arena_bytes": "the path-per-row HIR arena",
    "type_arena_bytes": "the type row",
    "preds_bytes": "the predicates",
    "def_index_bytes": "the def index",
    "strings_bytes": "the string buffer",
}


def _range(row, digits):
    """A range over the points: the estimator that shows a shape was measured."""
    if not row:
        return "-"
    low, high = row["range"]
    sep = "," if digits == 0 else ""
    return f"{low:{sep}.{digits}f}–{high:{sep}.{digits}f}"


def _median(row, digits):
    if not row:
        return "-"
    return f"{row['median']:,.{digits}f}"


def _reading_label(entry):
    """How one fit entry got its 1M figure: a measured rung or an extrapolation."""
    if entry.get("reading") == "measured":
        at = entry.get("measured_at") or {}
        return f"**measured** at {at.get('lines', 0):,} lines"
    largest = (entry.get("measured_at") or {}).get("largest_rung") or {}
    return (f"extrapolated {entry.get('extrapolation_factor', 0):.1f}x from the largest rung "
            f"({largest.get('lines', 0):,} lines)")


def _reading_prose(entry):
    """The reading as a clause: no nested brackets in the verdict sentence."""
    if entry.get("reading") == "measured":
        return "measured at 1,000,000 lines"
    largest = (entry.get("measured_at") or {}).get("largest_rung") or {}
    return (f"extrapolated {entry.get('extrapolation_factor', 0):.1f}x from a largest rung of "
            f"{largest.get('lines', 0):,} lines")


def _backtest_sentence(entry, name):
    """The fit's own out-of-sample error, printed beside the fit that carries it."""
    test = entry.get("backtest")
    if not test:
        return None
    predict = test.get("predict") or {}
    on = test.get("fit_on") or {}
    origin = (test.get("through_origin") or {}).get("total_mb") or {}
    inter = (test.get("with_intercept") or {}).get("total_mb") or {}
    hir_origin = (test.get("through_origin") or {}).get("hir_committed_mb") or {}
    return (f"The {name} fit's backtest holds out its largest rung ({predict.get('label', '?')} at "
            f"{predict.get('lines', 0):,} lines), fits the {on.get('points', 0)} below it, and "
            f"predicts that rung's total at {origin.get('predicted_mb', 0):.2f} MB against "
            f"{origin.get('measured_mb', 0):.2f} MB measured "
            f"({origin.get('error_pct', 0):+.2f}% through the origin; "
            f"{inter.get('error_pct', 0):+.2f}% with an intercept, which reads "
            f"{inter.get('predicted_mb', 0):.2f} MB). The HIR row's committed residual is "
            f"{hir_origin.get('error_pct', 0):+.2f}% there.")


def u16_files():
    """How many files, and how many bytes of width, a packed span can address."""
    return 65_535


def _pooled(value, digits):
    return "-" if not value else f"{value:,.{digits}f}"


def claims_markdown(payload):
    """The README's published U6 section, rendered from the artifact.

    Every number in it is re-derived by `decide()`, so the README cannot say
    one thing and the artifact another: `scripts/check_claims.py` renders this
    again from `real-source.json` and fails on a single character of drift.
    """
    verdict = payload.get("verdict") or {}
    if payload.get("error"):
        return f"**error** {payload['error']}\n"
    claims = verdict.get("claims") or {}
    real, tier = claims.get("real") or {}, claims.get("tier") or {}
    fits = verdict.get("fits") or {}
    budget = verdict.get("budget_mb") or BUDGET_MB
    metadata = payload.get("metadata") or {}
    bases = metadata.get("bases") or {}
    model, measured = bases.get("model"), bases.get("measured")
    lines = [f"`MB` is 10^6 bytes, the unit BUST-11's {LIBCORE_RMETA_MB:.1f} MB `libcore.rmeta` is "
             f"in. The metadata row has two bases, and every run prints both because the basis "
             f"alone can flip the verdict at the tier shape: the model's "
             f"{LAZY_INDEX_ROW_BYTES} B index row over a 1–3 KB on-disk item gives "
             f"{model['index_mb'][0]:.2f}–{model['index_mb'][1]:.2f} MB, and the measured on-disk "
             f"{metadata.get('bytes_per_item_on_disk') or 0:,.0f} B/item gives "
             f"{measured['index_mb'][1]:.2f} MB, "
             f"{measured['index_mb'][1] / LIBCORE_RMETA_MB:.1%} of libcore's "
             f"{LIBCORE_RMETA_MB:.1f} MB." if model and measured else "`MB` is 10^6 bytes.",
             "", "| fit | reading | HIR | metadata basis | metadata MB | total MB at 1M lines | "
                 f"vs the {budget:.0f} MB budget |", "|---|---|---|---|---:|---:|---:|"]
    for name, label in (("real", "real crates"), ("tier", "tier ladder")):
        for shape in SHAPES:
            for entry in fits.get(name, {}).get(shape) or []:
                delta = entry["total_mb"] - budget
                lines.append(
                    f"| {label} ({entry['points']} points) | {_reading_label(entry)} | {shape} | "
                    f"{entry['basis']} | {entry['metadata_index_mb']:.2f} | "
                    f"{entry['total_mb']:.2f} | "
                    f"{'over by' if delta >= 0 else 'under by'} {abs(delta):.2f} |"
                )
    lines += ["", "| gate | enforced by | reading | result |", "|---|---|---|---|"]
    for name, jobs in (("real", "the required `memory` job"),
                       ("tier", "the tier step in the `memory` job")):
        result = verdict.get(f"ok_{name}")
        state = verdict.get(f"{name}_gate") or "absent"
        show = ("indeterminate" if result is None and state == "indeterminate" else
                "-" if result is None else ("ok" if result else "over"))
        lines.append(f"| {name} | {jobs} | {state} | {show} |")
    for name, label in (("real", "real-crate"), ("tier", "tier ladder's")):
        entry = (fits.get(name, {}).get("scaled") or [{}])[0]
        rows = entry.get("per_arena_mb") or {}
        if not rows:
            continue
        arith = " + ".join(f"{rows.get(key) or 0:.2f}" for key in BUDGET_ROWS["scaled"])
        total = sum(rows.get(key) or 0 for key in BUDGET_ROWS["scaled"])
        if name == "real":
            lines += ["", f"The {label} rows at 1M lines, scaled HIR: {arith} = {total:.2f}, + "
                          f"{entry['metadata_index_mb']:.2f} metadata = "
                          f"**{entry['total_mb']:.2f} MB**, and {ROW_LABELS.get(entry['drives'], entry['drives'])} "
                          f"drives {entry['drives_share']:.0%} of it."]
        elif entry["reading"] == "measured":
            here = entry.get("measured_at") or {}
            lines.append(f"The tier's seven rows at {here.get('lines', 0):,} lines are measured, "
                         f"scaled HIR, and sum to {total:.2f} before metadata: {arith}.")
        else:
            lines.append(f"The {label} same rows sum to {total:.2f} before metadata: {arith}.")
    tier_pair = (fits.get("tier") or {}).get("scaled") or []
    if tier_pair:
        entry = tier_pair[0]
        slack = verdict.get("hir_slack") or {}
        missed = [row["label"] for row in slack.get("points") or [] if not row["ok"]]
        each = ", ".join("{}% at {}".format(row["hir_slack_pct"], row["label"])
                         for row in slack.get("points") or [])
        measured = entry.get("reading") == "measured"
        lines += ["", f"The tier's scaled HIR row is a pair at 1M lines, not a number: "
                  f"**{entry.get('hir_committed_mb') or 0.0:.2f} MB committed** (capacity) "
                  f"against **{entry.get('hir_live_mb') or 0.0:.2f} MB live** "
                  + ("measured at that rung. " if measured else "from the same fit. ")
                  + f"Its slack is {each} against a "
                  f"{slack.get('ceiling_pct', HIR_SLACK_CEILING_PCT):.0f}% ceiling, "
                  + (f"missed at {', '.join(missed)}: "
                     + ("the measured row is a reservation" if measured else
                        "the row the fit multiplies is a reservation")
                     + f", so it is quoted on the live basis until the arena "
                       f"reserves or chunks." if missed else
                     "met at every ladder point.")]
    for name, label in (("real", "real-crate"), ("tier", "tier")):
        sentence = _backtest_sentence((fits.get(name, {}).get("scaled") or [{}])[0], label)
        if sentence:
            lines += ["", sentence]
    tier_rung = (verdict.get("rungs") or {}).get("tier") or {}
    if tier_rung and tier_rung.get("reading") != "measured":
        lines += ["", f"**The tier's 1,000,000-line rung is unmeasured** "
                      f"({tier_rung.get('why', 'no point at that line count')}). Every tier "
                      f"figure at 1,000,000 lines in this table is an extrapolation from the "
                      f"fit stated on its row, and the tier gate is `indeterminate`: no budget "
                      f"comparison is made from an extrapolated total."]
    real_scaled, real_unscaled = fits.get("real", {}).get("scaled") or [], []
    tier_scaled = fits.get("tier", {}).get("scaled") or []
    tier_unscaled = fits.get("tier", {}).get("unscaled") or []
    if real_scaled and tier_scaled:
        worst_real = max(real_scaled, key=lambda entry: entry["total_mb"])
        worst_tier = max(tier_unscaled, key=lambda entry: entry["total_mb"]) if tier_unscaled \
            else max(tier_scaled, key=lambda entry: entry["total_mb"])
        tier_met = worst_tier["total_mb"] < budget
        lines += ["",
                  "**The verdict is split by density and both halves are load-bearing.** On real "
                  f"source ({_reading_prose(real_scaled[0])}) the six components land at "
                  + " and ".join(f"{entry['total_mb']:.2f} MB on the {entry['basis']} basis"
                                 for entry in real_scaled)
                  + f", {'under' if budget - worst_real['total_mb'] >= 0 else 'over'} by "
                  f"{abs(budget - worst_real['total_mb']):.2f} on the worst of those bases. On the "
                  f"tier ladder's denser shape ({_reading_prose(tier_scaled[0])}) the same rows "
                  "reach "
                  + " and ".join(f"{entry['total_mb']:.2f} MB on the {entry['basis']} basis"
                                 for entry in tier_scaled)
                  + f", and with a path row per node {worst_tier['total_mb']:.2f} MB on the "
                  f"{worst_tier['basis']} basis, "
                  + (f"under the {budget:.0f} MB budget by "
                     f"{budget - worst_tier['total_mb']:.2f}: both densities clear it, the "
                     f"real-crate figure under the required `memory` job and the tier figure under "
                     f"the same job, and the tier shape is a measured number executing the gate it "
                     f"was written for." if tier_met else
                     f"over the {budget:.0f} MB budget by "
                     f"{worst_tier['total_mb'] - budget:.2f}: the budget is met at the real-source "
                     f"density and missed at the tier density, and the tier shape is what a 10x "
                     f"claim has to survive, so the tier step stays red until that shape is "
                     f"fixed.")
                  + ("" if tier_scaled[0]["reading"] == "measured" else
                     " The tier half is not a measurement at 1,000,000 lines: it is an "
                     "extrapolation and is labelled as such.")]
    real_scaled_rows = (fits.get("real", {}).get("scaled") or [{}])[0].get("per_arena_mb") or {}
    if real:
        lines.append(
            "")
        lines.append(
            f"- **Bodies**: {_range(real['body_bytes_per_body'], 1)} B/body on real crates "
            f"(median {_median(real['body_bytes_per_body'], 1)} over {real['points']} points; "
            f"pooled fit {_pooled(real['body_bytes_per_body_pooled'], 1)}) against "
            f"{_range(tier.get('body_bytes_per_body'), 1)} on the tier ladder "
            f"(median {_median(tier.get('body_bytes_per_body'), 1)}; pooled fit "
            f"{_pooled(tier.get('body_bytes_per_body_pooled'), 1)}). The median body holds "
            f"{_median(real['stmts_per_body'], 1)} statements on real crates and "
            f"{_median(tier.get('stmts_per_body'), 1)} on the tier. Bodies per MLOC: "
            f"{_range(real['bodies_per_mloc'], 0)} on real crates (median "
            f"{_median(real['bodies_per_mloc'], 0)}; pooled fit "
            f"{_pooled(real['bodies_per_mloc_pooled'], 0)}) against "
            f"{_range(tier.get('bodies_per_mloc'), 0)} on tiers (median "
            f"{_median(tier.get('bodies_per_mloc'), 0)}; pooled fit "
            f"{_pooled(tier.get('bodies_per_mloc_pooled'), 0)}), where the budget model assumed "
            f"200,000. A range and a median are over the points, one per crate; a pooled fit is a "
            f"least-squares slope over them and is the only estimator that multiplies to a B/line "
            f"row, so the two are quoted side by side and neither replaces the other."
        )
        lines.append(
            f"- **HIR**: {_range(real['hir_bytes_per_node'], 1)} B/node with a path per row on "
            f"real crates (median {_median(real['hir_bytes_per_node'], 1)}), against "
            f"{_range(tier.get('hir_bytes_per_node'), 1)} on tiers (median "
            f"{_median(tier.get('hir_bytes_per_node'), 1)}). Nodes per line: "
            f"{_range(real['nodes_per_line'], 2)} on real crates (median "
            f"{_median(real['nodes_per_line'], 2)}) against {_range(tier.get('nodes_per_line'), 2)} "
            f"on the tier (median {_median(tier.get('nodes_per_line'), 2)}), and paths are "
            f"{_range(tier.get('path_share'), 3)} of the tier's counted nodes against "
            f"{_range(real['path_share'], 3)} on real crates. The scaled row is the unscaled "
            f"capacity times (nodes - paths) / nodes and nothing else: a model, never a measured "
            f"byte count. It changes how many nodes the row holds and not what a node costs, "
            f"so the per-node figure above is the same on either shape and the whole movement is "
            f"the path share."
        )
        lines.append(
            f"- **Types**: {_range(real['types_per_mloc'], 0)} declared types per MLOC on real "
            f"crates (median {_median(real['types_per_mloc'], 0)}; pooled fit "
            f"{_pooled(real['types_per_mloc_pooled'], 0)}) at "
            f"{_range(real['type_bytes_per_type'], 1)} B per declared type (median "
            f"{_median(real['type_bytes_per_type'], 1)}; pooled fit "
            f"{_pooled(real['type_bytes_per_type_pooled'], 1)}). The pooled pair multiplies to "
            f"{real_scaled_rows.get('type_arena_bytes') or 0:.2f} MB at 1M lines, under the 96 MB "
            f"the budget model assumed for its 3M monomorphised types, because the count is tens "
            f"of thousands of declared types per MLOC and not millions of instantiations. The "
            f"median pair is not that pair: the pooled fit weights by lines and the median is one "
            f"crate one vote, so the longest crates, which sit near the bottom of the range, pull "
            f"the fit below the median."
        )
    unattributed = verdict.get("unattributed")
    points_n = real.get("points") or len(payload.get("points") or [])
    if unattributed:
        lines.append(
            f"- **Attribution**: every raw `fn` and `let` keyword is claimed by exactly one region "
            f"— an item, a body statement, a skipped macro or attribute, a comment, a string or "
            f"char literal, or an `fn(..)` pointer type in code — and whatever no region claims is "
            f"its own row rather than a smaller share. On this run {unattributed['fns']:,} `fn` and "
            f"{unattributed['lets']:,} `let` keywords ({unattributed['share'][0]:.2%} and "
            f"{unattributed['share'][1]:.2%} of raw) land outside every modelled region, on "
            f"{', '.join(unattributed['points'])}: the construction is not yet identified, so the "
            f"share rows are bounded above and the run says so."
        )
    else:
        lines.append(
            f"- **Attribution**: every raw `fn` and `let` keyword is claimed by exactly one region "
            f"— an item, a body statement, a skipped macro or attribute, a comment, a string or "
            f"char literal, or an `fn(..)` pointer type in code — and whatever no region claims is "
            f"its own row rather than a smaller share. On this run the unclaimed rows read 0 on all "
            f"{points_n} points, so the share rows are exact and not bounded, and the reconcile "
            f"fails the run the moment a keyword lands outside every region."
        )
    lines.append("")
    return "\n".join(lines)


def ratio_of(part, whole):
    """`part` per `whole`, or None when there is no denominator."""
    return None if not whole else part / whole


def hir_slack_rows(points):
    """The HIR row's slack at every point of a subset, against the ceiling.

    A point that cannot produce its pair is left out rather than counted as
    zero slack: the pair's absence is caught at the gate, where it exits 2.
    """
    rows = []
    for point in points:
        live = point.get("hir_len_bytes")
        committed = point.get("hir_capacity_bytes")
        pct = point.get("hir_slack_pct")
        if live is None or committed is None or pct is None:
            continue
        rows.append({"label": point["label"], "lines": point.get("lines"),
                     "hir_len_bytes": live, "hir_capacity_bytes": committed,
                     "hir_slack_pct": pct, "ok": pct <= HIR_SLACK_CEILING_PCT})
    return rows


def gates(verdict):
    """`ok_real` and `ok_tier` as two results, None when a base has no verdict.

    A gate is under budget only when every one of its fits is: every HIR shape
    crossed with every metadata basis. One basis passing is not the gate. The
    tier gate additionally needs its 1,000,000-line rung measured: `None` there
    means indeterminate, never a pass earned by an extrapolated total.
    """
    def under(name):
        rows = verdict["fits"].get(name) or {}
        entries = [entry for shape in SHAPES for entry in rows.get(shape) or []]
        if not entries:
            return None
        return all(entry["total_mb"] < verdict["budget_mb"] for entry in entries)
    tier = under("tier") if verdict.get("tier_gate") == "measured" else None
    return under("real"), tier


def _label(verdict, name, lines_at):
    """One sentence for one gate: what fits, on which reading, shape and basis."""
    rows = verdict["fits"].get(name) or {}
    entries = [entry for shape in SHAPES for entry in rows.get(shape) or []]
    if not entries:
        return f"no {name} points in this run, so the {name} gate has no verdict"
    budget = verdict["budget_mb"]
    worst = max(entries, key=lambda entry: entry["total_mb"])
    rung = (verdict.get("rungs") or {}).get(name) or {}
    reading = rung.get("reading", "absent")
    if name == "tier" and verdict.get("tier_gate") != "measured":
        return (f"INDETERMINATE at {lines_at:,} lines: {rung.get('why', 'no tier points')}, so "
                f"there is no measured reading to compare with {budget:.0f} MB; the extrapolated "
                f"total is {worst['total_mb']:.2f} MB on the {worst['shape']} HIR shape and the "
                f"{worst['basis']} basis and it is labelled extrapolated, never ok")
    slack = verdict.get("hir_slack") or {}
    tail = ""
    if name == "tier" and slack.get("points"):
        missed = [row for row in slack["points"] if not row["ok"]]
        tail = (f"; the HIR slack ceiling of {slack['ceiling_pct']:.0f}% is "
                + ("met at every ladder point" if not missed else
                   "missed at " + ", ".join("{:.1f}% at {}".format(row["hir_slack_pct"],
                                                                   row["label"])
                                            for row in missed)))
    if reading != "measured":
        tail += (f"; the figure is {reading}: {rung.get('why', 'no point at that line count')}, "
                 f"and the row carries its model and backtest residual")
    if worst["total_mb"] >= budget:
        return (f"OVER budget on the {name} fit at {lines_at:,} lines: {worst['total_mb']:.2f} MB "
                f"on the {worst['shape']} HIR shape and the {worst['basis']} metadata basis, "
                f"over by {worst['total_mb'] - budget:.2f} against {budget:.0f} MB" + tail)
    return (f"UNDER budget on the {name} fit at {lines_at:,} lines on every HIR shape and "
            f"metadata basis: "
            + ", ".join(f"{entry['total_mb']:.2f} MB ({entry['shape']}, {entry['basis']})"
                        for entry in entries)
            + f" against {budget:.0f} MB, under by {budget - worst['total_mb']:.2f} on the "
            f"{worst['shape']} shape and {worst['basis']} basis" + tail)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="real_source", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=os.path.join("memory", "real"))
    ap.add_argument("--tiers", default="10k,100k",
                    help="comma-separated fixture tiers, or 'none'")
    ap.add_argument("--crates", default="mid,app", help="bench crates, or 'none'")
    ap.add_argument("--registry", default=None,
                    help="crates to read from the local cargo registry cache, `name` for the "
                         "newest cached version or `name@version`; defaults to the versions "
                         f"bench/app/Cargo.lock resolves")
    ap.add_argument("--rmeta-dir", action="append", default=[], dest="rmeta_dirs",
                    help="a cargo target dir to read decoded-metadata sizes from")
    ap.add_argument("--budget-s", type=float, default=900, help="wall budget for the whole run")
    ap.add_argument("--point-timeout-s", type=float, default=600)
    ap.add_argument("--ceiling-mb", type=float, default=BUDGET_MB)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--progress", action="store_true")
    ap.add_argument("--gate", choices=("real", "tier"), default="real",
                    help="which budget result this run's exit code reports: `real` is the "
                         "real-crate fit the required memory job enforces, `tier` is the "
                         "tier ladder's denser shape the memory job's tier step enforces")
    ap.add_argument("--claims", action="store_true",
                    help="print the README's real-source section instead of the summary, "
                         "rendered from this run's own points")
    ap.add_argument("--regrade",
                    help="re-derive every number from an artifact's own points instead of "
                         "measuring: the same arithmetic, read a second time")
    args = ap.parse_args(argv)

    started = time.monotonic()

    def log(message):
        if args.progress:
            print(message, file=sys.stderr, flush=True)

    def budgets_out():
        return args.budget_s and (time.monotonic() - started) > args.budget_s

    def names(value):
        return [part.strip() for part in (value or "").split(",")
                if part.strip() and part.strip() != "none"]

    args.tier_list = names(args.tiers)
    args.crate_list = names(args.crates)
    if args.registry is None:
        pins = lockfile_pins(BENCH_LOCK)
        args.registry = ",".join(pins) if pins else ",".join(REGISTRY_NAMES)
        if pins:
            log(f"registry: pinned from bench/app/Cargo.lock: {args.registry}")
    args.registry_list = names(args.registry)

    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)
    payload = {
        "ok": False, "points": [], "failed": [], "missing": [],
        "ceiling_mb": args.ceiling_mb, "slope": {},
        "metadata": {"libcore_rmeta_mb": LIBCORE_RMETA_MB, "index_mb": [0.0, 0.0],
                     "basis": "none", "lazy_index_row_bytes": LAZY_INDEX_ROW_BYTES,
                     "measured_on_disk": [], "bytes_per_item_on_disk": None,
                     "resident_fraction": [0.0, 0.0], "bases": {}, "note": ""},
        "verdict": {"label": "no verdict", "budget_mb": args.ceiling_mb, "total_mb": 0.0,
                    "drives": "-", "drives_share": 0.0, "per_arena_mb": {},
                    "reasons": []},
        "bodies_per_mloc": None,
    }

    if args.regrade:
        # A missing or empty artifact is a red result, named with the path it
        # looked for, not a KeyError deep in the arithmetic and never a pass.
        path = args.regrade if os.path.isabs(args.regrade) else os.path.join(ROOT, args.regrade)
        try:
            with open(path) as f:
                artifact = json.load(f)
        except (OSError, json.JSONDecodeError) as exc:
            payload["error"] = f"cannot read the artifact to regrade: {path}: {exc}"
            util_write(payload, out, args)
            return 2
        measured = artifact.get("points") or []
        metadata = artifact.get("metadata") or {}
        if len(measured) < 2 or not (metadata.get("bases") or {}):
            payload["error"] = (f"{path} holds {len(measured)} points and "
                                f"{len(metadata.get('bases') or {})} metadata bases, so it "
                                f"carries no number to re-derive")
            util_write(payload, out, args)
            return 2
        for point in measured:
            pair, why = hir_pair(point, point.get("label", "a point"))
            if pair is None:
                payload["error"] = (f"{path}: {why}. The pair is re-derived from each "
                                    f"point's own `arenas` block, never trusted from the "
                                    f"artifact's stored keys")
                util_write(payload, out, args)
                return 2
            point.update(pair)
        payload.update(decide(measured, metadata, args.ceiling_mb))
        payload["points"] = measured
        payload["metadata"] = metadata
        payload["regraded"] = os.path.relpath(path, ROOT)
        return gate_exit(payload, out, args)

    failure = build(args.point_timeout_s)
    if failure:
        payload["error"] = failure["error"]
        payload["stderr"] = failure.get("stderr")
        util_write(payload, out, args)
        return 2

    measured, failures = [], []
    # The artifacts keep every point that finished, so a timeout on a later tier
    # does not discard the smaller measurements that already exist.
    payload["points"] = measured
    for kind, label, lines, src in points_for(args, log):
        if src is None:
            payload["missing"].append(label)
            continue
        if budgets_out():
            payload["error"] = f"the {args.budget_s:g} s budget ran out before {label}"
            payload["failed"] = failures
            util_write(payload, out, args)
            return 3
        log(f"ingest {kind} {label}")
        data, error = run_point(src, args.point_timeout_s)
        if error:
            failures.append(error)
            continue
        schema = validate_point(data, label)
        if schema:
            failures.append(schema)
            continue
        data.update({"kind": kind, "label": label, "dir": src})
        if lines is not None:
            data["lines"] = lines
        del data["root"]
        if not data.get("lines"):
            failures.append(f"{label}: {kind} point has no lines to measure")
            continue
        if not data.get("bodies"):
            failures.append(f"{label}: {kind} point has {data['lines']:,} lines and no bodies, "
                            f"so its body row would be a division by zero")
            continue
        measured.append(data)

    missing = payload["missing"]
    if missing:
        payload["error"] = ("a requested crate is not in the local cargo cache, so the "
                            f"measurement is incomplete: {', '.join(missing)}")
        payload["failed"] = failures
        util_write(payload, out, args)
        return 2

    if failures:
        payload["failed"] = failures
        payload["ok"] = False
        util_write(payload, out, args)
        return 2

    if len(measured) < 2 or slope(measured, "body_arena_bytes") is None:
        payload["error"] = ("the slope needs at least two points with lines and bytes; "
                            f"measured {len(measured)}")
        util_write(payload, out, args)
        return 2
    if not any(p["kind"] in ("bench", "registry") for p in measured):
        payload["error"] = ("the gate is a real-crate fit at 1M lines and no real crate was "
                            "measured; a tier-only run has no verdict to give")
        util_write(payload, out, args)
        return 2
    metadata = rmeta_measure(args, measured, log)
    decided = decide(measured, metadata, args.ceiling_mb)
    payload.update(decided)
    payload["metadata"] = metadata
    return gate_exit(payload, out, args)


def tier_result(verdict):
    """The tier gate as the job enforces it: budget, slack ceiling, row gates.

    One function, so the exit code and the table cannot disagree about what the
    gate is. None means the run carried nothing to decide it with.
    """
    row_gates = verdict.get("hir_gates") or {}
    parts = [verdict.get("ok_tier"), verdict.get("ok_tier_slack"),
             (row_gates.get("row_bytes") or {}).get("ok"),
             (row_gates.get("arena_mb") or {}).get("ok")]
    return None if any(part is None for part in parts) else all(parts)


def pairless_points(points):
    """Points that cannot print the HIR row as a pair, by label."""
    return [point.get("label", "?") for point in points
            if any(key not in point for key in HIR_PAIR_KEYS)]


def gate_exit(payload, out, args):
    """The selected gate's exit code: 0 pass, 2 over budget or no points, 4 no reading.

    A run whose points carry no HIR pair is red here as well: the row cannot be
    printed as (live, committed), and a row that prints one number is the defect
    this instrument exists to remove. Exit 4 is the tier gate's third result: the
    artifact carries no point measured at 1,000,000 lines, so the gate is
    indeterminate and refuses to compare an extrapolation with the budget.
    """
    verdict = payload["verdict"]
    verdict["gate"] = args.gate
    verdict["label"] = verdict["labels"][args.gate]
    pairless = pairless_points(payload.get("points") or [])
    if pairless:
        payload["ok"] = False
        payload["error"] = (f"the HIR pair is absent from {len(pairless)} point(s) "
                            f"({', '.join(pairless[:5])}), so the row has no (live, committed) "
                            f"reading: a run that carries no pair gates nothing")
        verdict["label"] = "no HIR pair in this run, so the row has no verdict"
        util_write(payload, out, args)
        return 2
    # The tier gate is the budget, the slack ceiling and the packed row together:
    # a fit that clears 150 MB by reserving 40% more than it holds is not a shape.
    result = verdict["ok_real"] if args.gate == "real" else tier_result(verdict)
    payload["ok"] = bool(result)
    if result is None:
        if args.gate == "tier" and verdict.get("tier_gate") == "indeterminate":
            payload["error"] = (
                "the tier gate is indeterminate: "
                + (verdict["rungs"]["tier"].get("why") or "no 1,000,000-line point")
                + ", so no measured 1,000,000-line reading exists to compare with the budget. "
                  "The extrapolated figures are labelled `extrapolated` and are not a verdict")
            util_write(payload, out, args)
            return 4
        payload["error"] = (f"the {args.gate} gate has no points in this run, so it has "
                            f"nothing to gate: gate a run that measured them")
        payload["ok"] = False
        util_write(payload, out, args)
        return 2
    util_write(payload, out, args)
    return 0 if result else 2


def util_write(payload, out, args):
    with open(os.path.join(out, "real-source.json"), "w") as f:
        json.dump(payload, f, indent=2)
        f.write("\n")
    with open(os.path.join(out, "summary.md"), "w") as f:
        f.write(summary_markdown(payload))
    if getattr(args, "claims", False):
        sys.stdout.write(claims_markdown(payload))
    elif args.text:
        sys.stdout.write(summary_markdown(payload))
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
