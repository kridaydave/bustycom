#!/usr/bin/env python3
"""Round-trip every pinned crate through the flat store and gate the diff.

`flat_roundtrip` ingests a source tree, renders everything the store holds,
encodes the store to bytes, decodes it, renders again, and diffs all three
against the ingest's own audit log. This driver points it at the crates the
memory pipeline already measures — the bench crates and the registry crates
pinned by `bench/app/Cargo.lock` — and turns its JSON into a gate:

- a requested crate that is not in the local cargo cache is a failure, never a
  silent skip: the set of crates measured is part of the claim;
- an empty set fails, so a default that measured nothing cannot pass;
- any crate whose `store_diff_lines` or `source_diff_lines` is not zero fails;
- a clamped span is reported with its counter and does not pass quietly: the
  exit is 3 and the JSON names the row.

    ./scripts/roundtrip.py --out memory/roundtrip --text
    ./scripts/roundtrip.py --tiers none --crates mid --text

One JSON object on stdout, also written to `<out>/roundtrip.json`, plus a
Markdown summary at `<out>/roundtrip.md`. Exit 0 when every crate round-tripped,
2 on bad input or a missing instrument, 3 when the store lost something.
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CRATE = os.path.join(ROOT, "experiments", "flat-store")
MANIFEST = os.path.join(CRATE, "Cargo.toml")
BIN = os.path.join(CRATE, "target", "release", "flat_roundtrip")
LOCK = os.path.join(ROOT, "bench", "app", "Cargo.lock")


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def emit(obj, text_fn, args):
    out = text_fn(obj) if getattr(args, "text", False) else json.dumps(obj, indent=2)
    print(out)


def bad(message, args):
    emit({"error": message}, lambda d: f"busty: {d['error']}", args)
    sys.exit(2)


def toolchain_env():
    """`cargo` and `rustc` from the rustup shim directory, so they agree."""
    env = dict(os.environ)
    shims = os.path.expanduser("~/.cargo/bin")
    if os.path.isdir(shims):
        env["PATH"] = shims + os.pathsep + env.get("PATH", "")
    return env


def build(args):
    if os.path.exists(args.binary) and not args.rebuild:
        return args.binary
    done = subprocess.run(
        ["cargo", "build", "--release", "--bin", "flat_roundtrip", "--manifest-path", MANIFEST],
        cwd=ROOT, capture_output=True, text=True, timeout=900, env=toolchain_env(),
    )
    if done.returncode != 0:
        bad("cargo build failed: " + done.stderr[-1500:], args)
    binary = os.path.join(CRATE, "target", "release", "flat_roundtrip")
    if not os.path.exists(binary):
        bad(f"the build did not produce {binary}", args)
    return binary


def points(args):
    """(label, root) for every tree to round-trip, in pipeline order."""
    source = load("real_source", os.path.join(ROOT, "scripts", "real_source.py"))
    wanted = []
    for name in [c for c in args.crate_list if c]:
        root = os.path.join(ROOT, "bench", name, "src")
        if not os.path.isdir(root):
            bad(f"no such bench crate: bench/{name}", args)
        wanted.append((f"bench/{name}", root))
    pins = args.registry_list
    for spec in pins:
        name, version = spec.split("@", 1) if "@" in spec else (spec, None)
        entry, src = source.registry_crate(name, version)
        if entry is None:
            bad(f"registry crate {spec} is not in the local cargo cache", args)
        wanted.append((entry, src))
    return wanted


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", help="directory for roundtrip.json and roundtrip.md")
    ap.add_argument("--crates", default="mid,app", help="bench crates, comma separated")
    ap.add_argument("--registry", default=None,
                    help="registry crates to round-trip, name or name@version; "
                         "default: the pins bench/app/Cargo.lock resolves")
    ap.add_argument("--binary", default=BIN, help="flat_roundtrip binary")
    ap.add_argument("--rebuild", action="store_true", help="rebuild even if the binary exists")
    ap.add_argument("--budget-s", type=float, default=900.0)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--json", action="store_true", help="json output (default)")
    args = ap.parse_args(argv)

    args.crate_list = [c.strip() for c in args.crates.split(",") if c.strip()]
    if args.registry is None:
        source = load("real_source", os.path.join(ROOT, "scripts", "real_source.py"))
        args.registry_list = source.lockfile_pins(LOCK)
    else:
        args.registry_list = [c.strip() for c in args.registry.split(",") if c.strip()]

    chosen = points(args)
    if not chosen:
        bad("no crates to round-trip: an empty set cannot pass", args)

    binary = build(args)
    started = time.monotonic()
    done = subprocess.run([binary, *[root for _, root in chosen]],
                          capture_output=True, text=True, timeout=args.budget_s)
    wall_s = round(time.monotonic() - started, 3)
    payload = None
    for line in done.stdout.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                payload = json.loads(line)
            except json.JSONDecodeError:
                continue
    if payload is None:
        bad(f"flat_roundtrip printed no JSON (exit {done.returncode}): "
            + (done.stderr.strip()[-800:] or done.stdout[:400]), args)

    by_root = {crate.get("root"): crate for crate in payload.get("crates", [])}
    rows = []
    for label, root in chosen:
        crate = by_root.get(root)
        if crate is None:
            rows.append({"crate": label, "root": root, "measured": False,
                         "error": "the binary did not report this root"})
            continue
        rows.append({
            "crate": label,
            "root": root,
            "measured": True,
            "files": crate["files"],
            "lines": crate["lines"],
            "items": crate["items"],
            "defs": crate["defs"],
            "hir": crate["hir"],
            "bodies": crate["bodies"],
            "stmts": crate["stmts"],
            "locals": crate["locals"],
            "scopes": crate["scopes"],
            "types": crate["types"],
            "encoded_bytes": crate["encoded_bytes"],
            "store_sha256": crate["store_sha256"],
            "decode_sha256": crate["decode_sha256"],
            "store_diff_lines": crate["store_diff_lines"],
            "source_diff_lines": crate["source_diff_lines"],
            "span_width_clamped": crate["span_width_clamped"],
            "widest_span_read": crate["widest_span_read"],
            "widest_span_stored": crate["widest_span_stored"],
            "utf8_boundary_failures": crate["utf8_boundary_failures"],
            "reintern_failures": crate["reintern_failures"],
            "item_span_mismatches": crate["item_span_mismatches"],
            "ok": crate["ok"],
            "diff": crate["source_diff"][:5],
        })

    measured = [row for row in rows if row["measured"]]
    failures = [row["crate"] for row in rows if not row.get("measured") or not row["ok"]]
    totals = {
        "crates": len(chosen),
        "measured_crates": len(measured),
        "files": sum(row["files"] for row in measured),
        "lines": sum(row["lines"] for row in measured),
        "hir": sum(row["hir"] for row in measured),
        "defs": sum(row["defs"] for row in measured),
        "bodies": sum(row["bodies"] for row in measured),
        "encoded_bytes": sum(row["encoded_bytes"] for row in measured),
        "store_diff_lines": sum(row["store_diff_lines"] for row in measured),
        "source_diff_lines": sum(row["source_diff_lines"] for row in measured),
        "span_width_clamped": sum(row["span_width_clamped"] for row in measured),
    }
    gate = {
        "ok": not failures and len(measured) == len(chosen) and totals["hir"] > 0,
        "failures": failures,
        "empty_set": len(chosen) == 0,
        "store_diff_lines": totals["store_diff_lines"],
        "source_diff_lines": totals["source_diff_lines"],
    }
    report = {
        "reference": _reference(),
        "wall_s": wall_s,
        "totals": totals,
        "gate": gate,
        "crates": rows,
    }
    text = render_text(report)
    if args.out:
        os.makedirs(args.out, exist_ok=True)
        with open(os.path.join(args.out, "roundtrip.json"), "w") as handle:
            json.dump(report, handle, indent=2)
            handle.write("\n")
        with open(os.path.join(args.out, "roundtrip.md"), "w") as handle:
            handle.write(text + "\n")
    emit(report, lambda d: text, args)
    sys.exit(0 if gate["ok"] else 3)


def _reference():
    """The store's own version and the toolchain that built it."""
    env = toolchain_env()
    rustc = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, timeout=60, env=env)
    first = rustc.stdout.splitlines()[0] if rustc.stdout else "unknown"
    return {"rustc": first, "binary": os.path.basename(BIN)}


def _fmt(value, unit=""):
    if isinstance(value, float):
        return f"{value:,.1f}{unit}"
    return f"{value:,}{unit}"


def render_text(report):
    gate = report["gate"]
    rows = report["crates"]
    head = [
        "## Round trip: the store against the structure the counter read",
        "",
        f"`{report['reference']['rustc']}`. Every crate below was ingested, rendered, "
        "encoded to bytes, decoded, rendered again and diffed against the ingest's audit "
        "log. `store` is the store-against-its-decode diff, `source` the store-against-audit "
        "diff; both are line counts and both must be 0.",
        "",
        "| crate | files | lines | HIR nodes | defs | bodies | image B | store | source | clamped | ok |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for row in rows:
        if not row["measured"]:
            head.append(f"| {row['crate']} | - | - | - | - | - | - | - | - | - | missing |")
            continue
        head.append(
            "| {crate} | {files:,} | {lines:,} | {hir:,} | {defs:,} | {bodies:,} | "
            "{encoded_bytes:,} | {store_diff_lines} | {source_diff_lines} | "
            "{span_width_clamped} | {verdict} |".format(
                **row, verdict="yes" if row["ok"] else "no")
        )
    totals = report["totals"]
    head += [
        "",
        f"{totals['measured_crates']} of {totals['crates']} crates measured, "
        f"{totals['lines']:,} lines, {totals['hir']:,} HIR nodes, {totals['defs']:,} definitions, "
        f"{totals['bodies']:,} bodies. Diffs: store {totals['store_diff_lines']}, "
        f"source {totals['source_diff_lines']}. Clamped spans {totals['span_width_clamped']}.",
        "",
        f"Gate: **{'pass' if gate['ok'] else 'fail'}**"
        + (f" — failures: {', '.join(gate['failures'])}" if gate["failures"] else ""),
    ]
    for row in rows:
        for line in row.get("diff", []):
            head.append(f"- {row['crate']}: {line}")
    return "\n".join(head)


if __name__ == "__main__":
    main()
