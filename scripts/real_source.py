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
measured, 2 on a measurement error, 3 when the wall budget ran out.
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
# BUST-11's measured multiplier: monomorphised layouts per declared type, 1.0
# (low) to 25.2 (the generic-position probe). Model, used only for the note.
INSTANTIATION_MULTIPLIER = (1.0, 25.2)


# The budget's rows, from plans/rustc-memory-speed-plan.md: bodies, HIR, the
# type index (types plus their argument slices, elements and interner), the
# trait/outlives predicates and their interner, the def/sig/impl index and its
# interners, and the fixed decoded-metadata term. The verdict is the sum of all
# six, so no row can be left out of the arithmetic.
BUDGET_ROWS = {
    "folded": ("files_bytes", "body_arena_bytes", "hir_arena_bytes_folded",
               "type_arena_bytes", "preds_bytes", "def_index_bytes", "strings_bytes"),
    "upper": ("files_bytes", "body_arena_bytes", "hir_arena_bytes", "type_arena_bytes",
              "preds_bytes", "def_index_bytes", "strings_bytes"),
}


# The registry points, read from the bench crate's lockfile: the source label and
# the artifact file have to be the same version, so `rmeta` bytes are divided by
# the items of that crate and not of a neighbour the cache happens to hold.
REGISTRY_NAMES = ("anyhow", "serde", "serde_json", "regex-syntax", "regex-automata", "syn")
BENCH_LOCK = os.path.join(ROOT, "bench", "app", "Cargo.lock")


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


def slope(points, key):
    """Least-squares bytes per line over every point that has the key.

    A measured zero is an observation, not a missing one: a row that allocates
    nothing in a point (no predicates in a crate, say) belongs in the fit as the
    zero it is. Only a point that does not carry the key at all is left out.
    """
    pairs = [(p["lines"], p[key]) for p in points
             if p.get("lines") and p.get(key) is not None]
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


def summary_markdown(payload):
    """The artifact: every row, both bases, and a verdict that names its basis."""
    lines = ["### real-source arenas", ""]
    if payload.get("error"):
        lines.append(f"**error** {payload['error']}")
        return "\n".join(lines) + "\n"
    body = payload.get("bodies_per_mloc")
    lines.append(f"bodies per MLOC: {'-' if body is None else format(body, '.0f')}")
    lines.append("")
    lines.append("| point | kind | lines | bodies | bodies/MLOC | body B/line | HIR B/line "
                 "| HIR folded B/line | type B/line | preds B/line | defs B/line "
                 "| strings B/line | reserved B/line | fn/raw + outside | rss KB |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for point in payload["points"]:
        lines.append(
            "| {label} | {kind} | {lines:,} | {bodies:,} | {bodies_per_mloc:.0f} | "
            "{body_bytes_per_line:.2f} | {hir_bytes_per_line:.2f} | "
            "{hir_bytes_per_line_folded:.2f} | "
            "{type_bytes_per_line:.2f} | {preds_bytes_per_line:.2f} | "
            "{def_index_bytes_per_line:.2f} | {strings_bytes_per_line:.2f} | "
            "{reserved_bytes_per_line:.1f} | "
            "{attributed}/{raw} +{outside} | {rss} |".format(
                label=point["label"], kind=point["kind"], lines=point["lines"],
                bodies=point["bodies"], bodies_per_mloc=point["bodies_per_mloc"],
                body_bytes_per_line=point["body_bytes_per_line"],
                hir_bytes_per_line=point["hir_bytes_per_line"],
                hir_bytes_per_line_folded=point.get("hir_bytes_per_line_folded", 0.0),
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
    for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_folded",
                "type_arena_bytes", "preds_bytes", "def_index_bytes", "files_bytes",
                "strings_bytes", "reserved_bytes"):
        value = slopes.get(key)
        lines.append(f"| {key} | {'-' if value is None else format(value, '.3f')} |")
    per_unit = (payload.get("verdict") or {}).get("per_unit") or {}
    if per_unit:
        bodies_line = per_unit.get("bodies_per_mloc_pooled") or 0.0
        body_line = per_unit.get("body_arena_bytes_per_body_pooled") or 0.0
        lines += ["", "| per unit | value |", "|---|---:|"]
        lines.append(f"| bodies per MLOC (pooled fit) | {bodies_line:,.0f} |")
        lines.append(f"| body B/body (pooled fit) | {body_line:.1f} |")
        if bodies_line and body_line:
            product = bodies_line * body_line / 1_000_000.0
            lines.append(f"| bodies/MLOC x B/body / 1e6 | {product:.2f} B/line "
                         f"(row says {(slopes.get('body_arena_bytes') or 0.0):.2f}) |")
        for key in ("hir_bytes_per_node", "hir_bytes_per_node_folded", "stmts_per_body",
                    "locals_per_body", "scopes_per_body", "type_arena_bytes_per_type"):
            value = per_unit.get(key)
            lines.append(f"| {key} | {'-' if value is None else format(value, '.2f')} |")
    fits = (payload.get("verdict") or {}).get("fits") or {}
    lines += ["", "| fit | HIR | metadata basis | metadata MB | total MB at 1M lines | vs budget |",
              "|---|---|---|---:|---:|---:|"]
    for name in ("real", "tier"):
        for shape in ("folded", "upper"):
            for entry in fits.get(name, {}).get(shape) or []:
                delta = entry["total_mb"] - payload["verdict"]["budget_mb"]
                lines.append(
                    f"| {name} ({entry['points']} points) | {shape} | {entry['basis']} | "
                    f"{entry['metadata_index_mb']:.2f} | {entry['total_mb']:.2f} | "
                    f"{'over by' if delta >= 0 else 'under by'} {abs(delta):.2f} |"
                )
    verdict = payload.get("verdict") or {}
    lines += ["", f"**{verdict.get('label', 'no verdict')}**."]
    for shape in ("folded", "upper"):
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

    slopes = {
        key: slope(measured, key)
        for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_folded",
                    "type_arena_bytes", "preds_bytes", "def_index_bytes", "files_bytes",
                    "strings_bytes", "reserved_bytes")
    }
    if len(measured) < 2 or slopes["body_arena_bytes"] is None:
        payload["error"] = ("the slope needs at least two points with lines and bytes; "
                            f"measured {len(measured)}")
        util_write(payload, out, args)
        return 2
    payload["slope"] = slopes
    metadata = rmeta_measure(args, measured, log)

    def fit(subset, key):
        """Least squares over the subset; a single point is its own per-line rate."""
        fitted = slope(subset, key)
        if fitted is None and len(subset) == 1:
            return subset[0][key] / subset[0]["lines"] if subset[0].get("lines") else None
        return fitted

    lines_at = 1_000_000
    bases = metadata["bases"]
    basis_names = [name for name in ("model", "measured") if name in bases]

    def arena_rows(subset, hir_key):
        """Per-arena bytes at 1M lines for one subset: the rows partition the store."""
        rows = {}
        for key in BUDGET_ROWS["folded" if hir_key == "hir_arena_bytes_folded" else "upper"]:
            # A negative fit is noise around zero, not a negative byte count: a
            # row that the subset barely exercises reads as 0, never as a credit.
            rows[key] = max(fit(subset, key) or 0.0, 0.0) * lines_at
        return rows

    def project(subset, hir_key, basis_name):
        """One subset on one metadata basis: the arena rows plus the fixed term."""
        rows = arena_rows(subset, hir_key)
        meta = bases[basis_name]["index_bytes"][1]
        total = sum(rows.values()) + meta
        driver = max(rows, key=rows.get)
        return {
            "basis": basis_name,
            "points": len(subset),
            "per_arena_mb": {key: round(value / 1_000_000.0, 2) for key, value in rows.items()},
            "metadata_index_mb": round(meta / 1_000_000.0, 2),
            "total_mb": round(total / 1_000_000.0, 2),
            "drives": driver,
            "drives_share": round(rows[driver] / total, 4) if total else 0.0,
        }

    real = [p for p in measured if p["kind"] in ("bench", "registry")]
    tier = [p for p in measured if p["kind"] == "tier"]
    if not real:
        payload["error"] = ("the gate is a real-crate fit at 1M lines and no real crate was "
                            "measured; a tier-only run has no verdict to give")
        util_write(payload, out, args)
        return 2
    fits = {}
    for name, subset in (("real", real), ("tier", tier)):
        if not subset:
            # No points, no fit: an empty subset is absent from the table rather
            # than projected as a row of zeros that reads like a measurement.
            continue
        fits[name] = {
            "folded": [project(subset, "hir_arena_bytes_folded", b) for b in basis_names],
            "upper": [project(subset, "hir_arena_bytes", b) for b in basis_names],
        }
    slope_bodies = slope(measured, "bodies")
    bodies_per_mloc_pooled = slope_bodies * 1_000_000.0 if slope_bodies else None
    body_bytes_per_body_pooled = None
    if slope_bodies and slopes["body_arena_bytes"] is not None:
        body_bytes_per_body_pooled = slopes["body_arena_bytes"] / slope_bodies
    bodies_per_mloc = median([p["bodies_per_mloc"] for p in measured])

    # The gate is 1M lines of real source: the real-crate fit is the verdict and
    # the tier ladder is the scale check that says the cost is per line. Both are
    # quoted on every metadata basis, because the basis alone can flip the
    # verdict at tier shape and a number that names no basis settles nothing.
    gauge = {"real": fits["real"]["folded"][0]}
    over = [entry for entry in fits["real"]["folded"] if entry["total_mb"] >= args.ceiling_mb]
    verdict = {
        "budget_mb": args.ceiling_mb,
        "at_line": lines_at,
        "unit": "MB is 10^6 bytes, the unit BUST-11's 63.2 MB libcore.rmeta is in",
        "bases": basis_names,
        "fits": fits,
        "bodies_per_mloc": bodies_per_mloc,
        "total_mb": gauge["real"]["total_mb"],
        "upper_mb": fits["real"]["upper"][0]["total_mb"],
        "basis": gauge["real"]["basis"],
        "drives": gauge["real"]["drives"],
        "drives_share": gauge["real"]["drives_share"],
        "per_arena_mb": gauge["real"]["per_arena_mb"],
        "upper_per_arena_mb": fits["real"]["upper"][0]["per_arena_mb"],
        "metadata_index_mb": gauge["real"]["metadata_index_mb"],
        "per_unit": {
            # Pooled ratios, so the row multiplies to its own slope: bodies/MLOC
            # x B/body / 1e6 is the body_arena_bytes B/line row, exactly.
            "bodies_per_mloc_pooled": bodies_per_mloc_pooled,
            "body_arena_bytes_per_body_pooled": body_bytes_per_body_pooled,
            "body_arena_bytes_per_body": median(
                [p["body_arena_bytes_per_body"] for p in measured]),
            "hir_bytes_per_node": median([p["hir_bytes_per_node"] for p in measured]),
            "hir_bytes_per_node_folded": median(
                [p["hir_bytes_per_node_folded"] for p in measured]),
            "stmts_per_body": median([p["stmts_per_body"] for p in measured]),
            "locals_per_body": median([p["locals_per_body"] for p in measured]),
            "scopes_per_body": median([p["scopes_per_body"] for p in measured]),
            "type_arena_bytes_per_type": median([
                p["type_arena_bytes"] / p["store"]["types"] for p in measured if p["store"]["types"]
            ]),
        },
        "reasons": [],
    }
    real_folded = fits["real"]["folded"]
    tier_folded = fits["tier"]["folded"] if "tier" in fits else []
    tier_upper = fits["tier"]["upper"] if "tier" in fits else []
    worst_tier = max(tier_upper, key=lambda entry: entry["total_mb"]) if tier_upper else None
    tier_over = [entry for entry in tier_upper if entry["total_mb"] >= args.ceiling_mb]
    if over:
        verdict["label"] = (
            f"OVER budget on real source at 1M lines: {over[0]['total_mb']:.2f} MB on the "
            f"{over[0]['basis']} metadata basis, over by "
            f"{over[0]['total_mb'] - args.ceiling_mb:.2f} against {args.ceiling_mb:.0f} MB"
        )
        for entry in over:
            verdict["reasons"].append(
                f"real-crate fit on the {entry['basis']} metadata basis is "
                f"{entry['total_mb']:.2f} MB at 1M lines, over the budget"
            )
    else:
        verdict["label"] = (
            f"UNDER budget on real source at 1M lines on every metadata basis: "
            + ", ".join(
                f"{entry['total_mb']:.2f} MB ({entry['basis']})" for entry in real_folded
            )
            + f" against {args.ceiling_mb:.0f} MB, under by "
            f"{args.ceiling_mb - real_folded[0]['total_mb']:.2f} on the "
            f"{real_folded[0]['basis']} basis"
        )
        if worst_tier and tier_folded:
            shape = "over" if worst_tier in tier_over else "under"
            verdict["reasons"].append(
                f"the tier ladder at 1M lines is {tier_folded[0]['total_mb']:.2f} MB folded and "
                f"{worst_tier['total_mb']:.2f} MB with a path per row on the "
                f"{worst_tier['basis']} basis: {shape} the budget by "
                f"{abs(worst_tier['total_mb'] - args.ceiling_mb):.2f}, so the real-source "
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
            f"the construction is not yet identified, so the share rows are lower "
            f"bounds and the reconcile flags it rather than passing"
        )
    if body_bytes_per_body_pooled:
        verdict["reasons"].append(
            f"body arenas reach the budget floor at "
            f"{args.ceiling_mb * 1_000_000.0 / body_bytes_per_body_pooled:.0f} bodies at the "
            f"pooled {body_bytes_per_body_pooled:.1f} B/body: a design has to beat that"
        )
    verdict["reasons"].append(
        "structural counts from real source, not the HIR rustc would build: macro bodies, "
        "cfg and type inference are invisible here"
    )

    payload.update({
        "ok": not over,
        "points": measured,
        "slope": slopes,
        "metadata": metadata,
        "verdict": verdict,
        "bodies_per_mloc": bodies_per_mloc,
        "budget_s": args.budget_s,
        "wall_s": round(time.monotonic() - started, 1),
    })
    util_write(payload, out, args)
    return 2 if over else 0


def util_write(payload, out, args):
    with open(os.path.join(out, "real-source.json"), "w") as f:
        json.dump(payload, f, indent=2)
        f.write("\n")
    with open(os.path.join(out, "summary.md"), "w") as f:
        f.write(summary_markdown(payload))
    if args.text:
        sys.stdout.write(summary_markdown(payload))
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
