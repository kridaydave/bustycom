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
    "folded": ("body_arena_bytes", "hir_arena_bytes_folded", "type_arena_bytes",
               "preds_bytes", "index_bytes"),
    "upper": ("body_arena_bytes", "hir_arena_bytes", "type_arena_bytes",
              "preds_bytes", "index_bytes"),
}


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


def registry_crate(name):
    """The source dir of the newest cached version of `name`, or None."""
    for base in glob.glob(REGISTRY_GLOB):
        if not os.path.isdir(base):
            continue
        matches = []
        for entry in os.listdir(base):
            stem = entry.rsplit("-", 1)[0] if entry.count("-") else entry
            if stem == name:
                matches.append(entry)
        for entry in sorted(matches, reverse=True):
            src = os.path.join(base, entry, "src")
            if os.path.isdir(src):
                return entry, src
    return None, None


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
    for name in args.registry_list:
        entry, src = registry_crate(name)
        if entry is None:
            log(f"registry: {name} is not in the local cargo cache")
            points.append(("registry", name, None, None))
            continue
        points.append(("registry", entry, None, src))
    return points


def slope(points, key):
    """Least-squares bytes per line over every point that has the key."""
    pairs = [(p["lines"], p[key]) for p in points if p.get("lines") and p.get(key)]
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
    if measured_per_item:
        fraction = LAZY_INDEX_ROW_BYTES / measured_per_item
        bounds = (libcore_bytes * fraction, libcore_bytes * fraction)
        basis = "measured"
    else:
        fraction = (LAZY_INDEX_ROW_BYTES / 3072.0, LAZY_INDEX_ROW_BYTES / 1024.0)
        bounds = (libcore_bytes * fraction[0], libcore_bytes * fraction[1])
        basis = "model"
    return {
        "libcore_rmeta_mb": LIBCORE_RMETA_MB,
        "lazy_index_row_bytes": LAZY_INDEX_ROW_BYTES,
        "measured_on_disk": on_disk,
        "bytes_per_item_on_disk": measured_per_item,
        "resident_fraction": [round(fraction if measured_per_item else fraction[0], 4),
                              round(fraction if measured_per_item else fraction[1], 4)],
        "index_bytes": [round(bounds[0]), round(bounds[1])],
        "index_mb": [round(bounds[0] / 1_000_000.0, 2), round(bounds[1] / 1_000_000.0, 2)],
        "basis": basis,
        "note": ("a per-item lazy decode keeps an index row resident, not the "
                 "decoded item body; the row size is a model and the on-disk "
                 "per-item size is measured where a target dir holds .rmeta"),
    }


def summary_markdown(payload):
    lines = ["### real-source arenas", ""]
    if payload.get("error"):
        lines.append(f"**error** {payload['error']}")
        return "\n".join(lines) + "\n"
    lines.append("| point | kind | lines | bodies | bodies/MLOC | body B/line | HIR B/line "
                 "| HIR folded B/line | type B/line | preds B/line | index B/line "
                 "| reserved B/line | fn/keyword | rss KB |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for point in payload["points"]:
        lines.append(
            "| {label} | {kind} | {lines:,} | {bodies:,} | {bodies_per_mloc:.0f} | "
            "{body_bytes_per_line:.2f} | {hir_bytes_per_line:.2f} | "
            "{hir_bytes_per_line_folded:.2f} | "
            "{type_bytes_per_line:.2f} | {preds_bytes_per_line:.2f} | "
            "{index_bytes_per_line:.2f} | {reserved_bytes_per_line:.1f} | "
            "{fns}+{hidden}/{raw} | {rss} |".format(
                label=point["label"], kind=point["kind"], lines=point["lines"],
                bodies=point["bodies"], bodies_per_mloc=point["bodies_per_mloc"],
                body_bytes_per_line=point["body_bytes_per_line"],
                hir_bytes_per_line=point["hir_bytes_per_line"],
                hir_bytes_per_line_folded=point.get("hir_bytes_per_line_folded", 0.0),
                type_bytes_per_line=point["type_bytes_per_line"],
                preds_bytes_per_line=point["preds_bytes_per_line"],
                index_bytes_per_line=point["index_bytes_per_line"],
                reserved_bytes_per_line=point["reserved_bytes_per_line"],
                fns=point["counts"]["fns"],
                hidden=point["hidden_fns"],
                raw=point["raw_fn_keywords"],
                rss=point.get("peak_rss_kb") or "-",
            )
        )
    slopes = payload.get("slope") or {}
    lines += ["", "| slope | bytes per line |", "|---|---:|"]
    for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_folded",
                "type_arena_bytes", "preds_bytes", "index_bytes", "reserved_bytes"):
        value = slopes.get(key)
        lines.append(f"| {key} | {'-' if value is None else format(value, '.3f')} |")
    fits = (payload.get("verdict") or {}).get("fits") or {}
    for name in ("real", "tier"):
        entry = fits.get(name) or {}
        if not entry:
            continue
        lines_, meta = entry["bytes_per_line"], entry["metadata_index_mb"]
        arith = " + ".join(
            f"{lines_.get(key) or 0:.2f}" for key in BUDGET_ROWS["folded"]
        )
        lines += ["", f"{name} fit ({entry['points']} points), MB at 1M lines = "
                      f"({arith}) x 1M / 1e6 + {meta:.2f} fixed = **{entry['total_mb']:.2f} vs "
                      f"{entry['upper_mb']:.2f}** (folded: a path folds into its expression; "
                      f"the second figure keeps one row per path)"]

    verdict = payload.get("verdict") or {}
    lines += ["", f"**{verdict.get('label', 'no verdict')}** — bodies + HIR + type arena + "
                  f"lazy metadata index project {verdict.get('total_mb', 0.0):.1f} MB at 1M lines "
                  f"against a {verdict.get('budget_mb', BUDGET_MB):.0f} MB budget, with a path "
                  f"row folded into its expression; {verdict.get('upper_mb', 0.0):.1f} MB if every "
                  f"path keeps its own row ({verdict.get('drives', '-')} drives "
                  f"{verdict.get('drives_share', 0.0):.0%} of it)."]
    for line in verdict.get("reasons") or []:
        lines.append(f"- {line}")
    metadata = payload.get("metadata") or {}
    lines += ["", f"decoded metadata: libcore.rmeta {metadata.get('libcore_rmeta_mb', 0.0)} MB on disk, "
                  f"per-item lazy index {metadata.get('index_mb', [0.0, 0.0])[0]:.1f}-"
                  f"{metadata.get('index_mb', [0.0, 0.0])[1]:.1f} MB resident "
                  f"({metadata.get('basis', 'none')})"]
    for error in payload.get("failed") or []:
        lines.append(f"- **failed** {error}")
    missing = payload.get("missing") or []
    if missing:
        lines.append(f"- not in the local cargo cache: {', '.join(missing)}")
    lines.append("")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="real_source", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=os.path.join("memory", "real"))
    ap.add_argument("--tiers", default="10k,100k",
                    help="comma-separated fixture tiers, or 'none'")
    ap.add_argument("--crates", default="mid,app", help="bench crates, or 'none'")
    ap.add_argument("--registry", default="syn,serde_json,regex-syntax",
                    help="crates to read from the local cargo registry cache")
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
    args.registry_list = names(args.registry)

    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)
    payload = {
        "ok": False, "points": [], "failed": [], "missing": [],
        "ceiling_mb": args.ceiling_mb, "slope": {},
        "metadata": {"libcore_rmeta_mb": LIBCORE_RMETA_MB, "index_mb": [0.0, 0.0],
                     "basis": "none", "lazy_index_row_bytes": LAZY_INDEX_ROW_BYTES,
                     "measured_on_disk": [], "bytes_per_item_on_disk": None,
                     "resident_fraction": [0.0, 0.0], "note": ""},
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
        measured.append(data)

    if failures:
        payload["failed"] = failures
        payload["ok"] = False
        util_write(payload, out, args)
        return 2

    slopes = {
        key: slope(measured, key)
        for key in ("body_arena_bytes", "hir_arena_bytes", "hir_arena_bytes_folded",
                    "type_arena_bytes", "preds_bytes", "index_bytes", "reserved_bytes")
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

    real = [p for p in measured if p["kind"] in ("bench", "registry")]
    tiers = [p for p in measured if p["kind"] == "tier"]
    bodies_per_mloc = median([p["bodies_per_mloc"] for p in measured])
    bodies = median([p["bodies"] / p["lines"] for p in measured if p["lines"]])
    per_line = {
        "bodies": bodies,
        "body_arena_bytes": slopes["body_arena_bytes"],
        "hir_arena_bytes": slopes["hir_arena_bytes"],
        "hir_arena_bytes_folded": slopes["hir_arena_bytes_folded"],
        "type_arena_bytes": slopes["type_arena_bytes"],
        "preds_bytes": slopes["preds_bytes"],
        "index_bytes": slopes["index_bytes"],
        "metadata_index_bytes": (
            max(metadata["index_bytes"])
            if metadata["index_bytes"] else None
        ),
    }
    lines_at = 1_000_000

    def project(subset, hir_key):
        """Per-arena bytes at 1M lines for one subset, plus the fixed metadata term."""
        projected = {}
        for key in BUDGET_ROWS["folded" if hir_key == "hir_arena_bytes_folded" else "upper"]:
            # A negative fit is noise around zero, not a negative byte count: a
            # row that the subset barely exercises reads as 0, never as a credit.
            projected[key] = max(fit(subset, key) or 0.0, 0.0) * lines_at
        projected["metadata_index_bytes"] = per_line["metadata_index_bytes"] or 0.0
        total = sum(projected.values())
        driver = max(projected, key=projected.get)
        return projected, total, driver, (projected[driver] / total if total else 0.0)

    # The gate is 1M lines of real source, so the real-crate fit is the verdict;
    # the tier ladder is the scale check that says the cost is per line.
    projected, total_bytes, drives, drives_share = project(real, "hir_arena_bytes_folded")
    folded_mb = total_bytes / 1_000_000.0
    upper_projected, upper_bytes, _, _ = project(real, "hir_arena_bytes")
    upper_mb = upper_bytes / 1_000_000.0
    tier_folded = project(tiers, "hir_arena_bytes_folded")
    tier_upper = project(tiers, "hir_arena_bytes")
    total_mb = folded_mb
    verdict = {
        "label": ("UNDER budget" if folded_mb < args.ceiling_mb else "OVER budget"),
        "budget_mb": args.ceiling_mb,
        "total_mb": round(folded_mb, 2),
        "upper_mb": round(upper_mb, 2),
        "drives": drives,
        "drives_share": drives_share,
        "per_arena_mb": {key: round(value / 1_000_000.0, 2) for key, value in projected.items()},
        "upper_per_arena_mb": {key: round(value / 1_000_000.0, 2)
                               for key, value in upper_projected.items()},
        "at_line": lines_at,
        "unit": "MB is 10^6 bytes, the unit BUST-11's 63.2 MB libcore.rmeta is in",
        "fits": {
            "real": {
                "points": len(real),
                "bytes_per_line": {
                    key: fit(real, key)
                    for key in BUDGET_ROWS["folded"]
                },
                "metadata_index_mb": round(per_line["metadata_index_bytes"] / 1_000_000.0, 2),
                "total_mb": round(folded_mb, 2),
                "upper_mb": round(upper_mb, 2),
            },
            "tier": {
                "points": len(tiers),
                "bytes_per_line": {
                    key: fit(tiers, key)
                    for key in BUDGET_ROWS["folded"]
                },
                "metadata_index_mb": round(per_line["metadata_index_bytes"] / 1_000_000.0, 2),
                "total_mb": round(tier_folded[1] / 1_000_000.0, 2),
                "upper_mb": round(tier_upper[1] / 1_000_000.0, 2),
            },
        },
        "bodies_per_mloc": bodies_per_mloc,
        "per_unit": {
            "body_arena_bytes_per_body": median([p["body_arena_bytes_per_body"] for p in measured]),
            "hir_bytes_per_node": median([p["hir_bytes_per_node"] for p in measured]),
            "stmts_per_body": median([p["stmts_per_body"] for p in measured]),
            "locals_per_body": median([p["locals_per_body"] for p in measured]),
            "scopes_per_body": median([p["scopes_per_body"] for p in measured]),
            "type_arena_bytes_per_type": median([
                p["type_arena_bytes"] / p["store"]["types"] for p in measured if p["store"]["types"]
            ]),
        },
        "reasons": [],
    }
    if drives == "body_arena_bytes":
        body_bytes_per_body = verdict["per_unit"]["body_arena_bytes_per_body"]
        verdict["reasons"].append(
            f"body arenas reach the budget floor at "
            f"{args.ceiling_mb * 1_000_000.0 / body_bytes_per_body:.0f} bodies: a design has to "
            f"beat {body_bytes_per_body:.0f} B/body at the measured shape"
        )
    verdict["reasons"].append(
        "structural counts from real source, not the HIR rustc would build: macro bodies, "
        "cfg and type inference are invisible here"
    )

    payload.update({
        "ok": True,
        "points": measured,
        "slope": slopes,
        "per_line": per_line,
        "metadata": metadata,
        "verdict": verdict,
        "bodies_per_mloc": bodies_per_mloc,
        "budget_s": args.budget_s,
        "wall_s": round(time.monotonic() - started, 1),
    })
    util_write(payload, out, args)
    return 0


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
