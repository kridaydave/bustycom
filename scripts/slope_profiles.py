#!/usr/bin/env python3
"""Put two build profiles' slopes side by side, from their own head-to-head runs.

Every memory number this repository publishes comes from a `debug` build of
`bustc`, which is not the compiler anyone would ship: an optimised build does not
inline the same way, keeps fewer temporaries alive and lays out much less code, so
whether it raises or lowers peak RSS is an empirical question. This reads one
`head-to-head.json` per profile -- written by `head_to_head.py --attribution` on
the same ladder, on the same host, in the same job -- and states each arm's slope
in kB per 1k lines beside the other, plus the ratio between them.

Neither slope is substituted for the other. A payload that reports one profile's
peak under another's name is the failure this exists to prevent, so every row
carries the profile its artifact recorded and a row with no profile is refused.

Nothing here is a measurement: it is arithmetic over artifacts already written.
One JSON object on stdout, also `<out>/profiles.json` beside `<out>/summary.md`.
Exit 0 when every artifact carried a claimable slope for its profile, 2 when one
did not, 4 when an artifact is missing or unreadable.

  ./scripts/slope_profiles.py --debug memory/scaling --release memory/scaling-release --text
  ./scripts/slope_profiles.py --artifact debug=memory/scaling --artifact release=memory/scaling-release
"""

import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import util  # noqa: E402

ARTIFACT = "head-to-head.json"


def _ratio(value):
    """The scaling block's ratio at a rung: a number, or a block carrying one."""
    if isinstance(value, dict):
        return value.get("value")
    return value


def read_artifact(path):
    """The scaling block and the profile of the binary that produced it."""
    full = path if os.path.isfile(path) else os.path.join(
        path if os.path.isabs(path) else os.path.join(ROOT, path), ARTIFACT)
    if not os.path.isfile(full):
        return {"error": "no %s at %s" % (ARTIFACT, full)}
    try:
        with open(full) as f:
            payload = json.load(f)
    except (OSError, ValueError) as exc:
        return {"error": "cannot read %s: %s" % (full, exc)}
    profile = (payload.get("bustc") or {}).get("profile")
    scaling = payload.get("scaling") or {}
    fits = scaling.get("fits") or {}
    bustc_fit = fits.get("bustc") or {}
    rustc_fit = fits.get("rustc") or {}
    slope = bustc_fit.get("marginal_kb_per_klines") or bustc_fit.get("slope_kb_per_klines")
    rustc_slope = rustc_fit.get("marginal_kb_per_klines") or rustc_fit.get("slope_kb_per_klines")
    # The slope a profile is compared on is the one over each arm's own
    # `VmHWM`: exact, one high-water per process, and so the same quantity on
    # both build profiles even when a backend child's residency differs. The
    # whole-tree fit is a different, larger number and is carried beside it,
    # never substituted for it.
    tree_fits = scaling.get("tree_fits") or {}
    tree_bustc = tree_fits.get("bustc") or {}
    tree_rustc = tree_fits.get("rustc") or {}
    row = {
        "artifact": os.path.relpath(full, ROOT),
        "profile": profile,
        "rungs": scaling.get("rungs"),
        "lines": [s.get("lines") for s in scaling.get("series") or []],
        "bustc_kb_per_klines": slope,
        "rustc_kb_per_klines": rustc_slope,
        "slope_basis": bustc_fit.get("basis"),
        "bustc_tree_kb_per_klines": (tree_bustc.get("marginal_kb_per_klines")
                                     or tree_bustc.get("slope_kb_per_klines")),
        "rustc_tree_kb_per_klines": (tree_rustc.get("marginal_kb_per_klines")
                                     or tree_rustc.get("slope_kb_per_klines")),
        "bustc_intercept_kb": bustc_fit.get("intercept_kb"),
        "held_out_pct": (bustc_fit.get("held_out") or {}).get("residual_pct"),
        "ratio_first": _ratio(scaling.get("ratio_first")),
        "ratio_last": _ratio(scaling.get("ratio_last")),
        "direction": scaling.get("direction"),
        "host": (payload.get("host") or {}).get("hostname"),
        "noise": ((payload.get("host") or {}).get("noise") or {}).get("level"),
        "can_claim_differences": ((payload.get("host") or {}).get("noise") or {})
                                 .get("can_claim_differences"),
    }
    problems = []
    if payload.get("ok") is not True:
        problems.append("%s: the run reports %s" % (row["artifact"], payload.get("error")))
    if not profile:
        problems.append("%s: the artifact records no build profile" % row["artifact"])
    if not slope or not rustc_slope:
        reasons = " / ".join(r for r in (bustc_fit.get("refused"), rustc_fit.get("refused"))
                             if r)
        problems.append("%s: no claimable slope in the scaling block%s"
                        % (row["artifact"], ": " + reasons if reasons else ""))
    row["problems"] = problems
    return row


def summarise(rows):
    """Each profile's slope, and what the release build moved it to."""
    good = [r for r in rows if not r.get("problems") and r.get("bustc_kb_per_klines")]
    out = {"profiles": len(good), "rows": good}
    by_profile = {r["profile"]: r for r in good}
    debug, release = by_profile.get("debug"), by_profile.get("release")
    if debug and release and debug is not release:
        moved = release["bustc_kb_per_klines"] / debug["bustc_kb_per_klines"]
        out["release_vs_debug"] = round(moved, 3)
        out["release_kb_per_klines"] = release["bustc_kb_per_klines"]
        out["debug_kb_per_klines"] = debug["bustc_kb_per_klines"]
        out["moved"] = "materially" if abs(moved - 1.0) >= 0.10 else "not materially"
        out["verdict"] = (
            "a release build of bustc grows %.1f kB per 1k lines against the debug build's "
            "%.1f, %.2fx, which moves the slope %s -- %s"
            % (release["bustc_kb_per_klines"], debug["bustc_kb_per_klines"], moved,
               out["moved"],
               "so the 10x target is stated against the release slope"
               if out["moved"] == "materially"
               else "so the cut the 10x target needs is architectural, not a build-flag artefact"))
    else:
        out["release_vs_debug"] = None
        out["verdict"] = ("one profile measured: %s" % ", ".join(sorted(by_profile))
                          if by_profile else "no profile measured a slope")
    return out


def render(summary):
    lines = ["### the same ladder on each build profile", ""]
    if not summary["rows"]:
        lines.append("no artifact carried a claimable slope")
        return "\n".join(lines) + "\n"
    lines.append("| profile | rungs | lines | bustc kB/1k lines | rustc kB/1k lines | "
                 "ratio at first -> last | held-out |")
    lines.append("|---|---:|---|---:|---:|---|---:|")
    for r in summary["rows"]:
        first, last = r.get("ratio_first"), r.get("ratio_last")
        held = r.get("held_out_pct")
        lines.append("| %s | %s | %s | **%.1f** | %.1f | %s -> %s | %s |"
                     % (r["profile"], r.get("rungs"), "-".join(str(x) for x in r.get("lines") or []),
                        r["bustc_kb_per_klines"], r["rustc_kb_per_klines"],
                        "-" if first is None else "%.2fx" % first,
                        "-" if last is None else "%.2fx" % last,
                        "-" if held is None else "%.2f%%" % held))
    bases = sorted({r.get("slope_basis") or "an unrecorded basis" for r in summary["rows"]})
    lines.append("")
    lines.append("slope basis: %s. The whole-tree slopes the same artifacts carry -- %s -- "
                 "include every process the compiler runs, so they are a larger number and "
                 "are never read as this one."
                 % ("; ".join(bases),
                    ", ".join("%s %s" % (r["profile"], "-" if r.get("bustc_tree_kb_per_klines") is None
                                         else "%.1f kB" % r["bustc_tree_kb_per_klines"])
                              for r in summary["rows"])))
    lines += ["", summary["verdict"]]
    problems = [p for r in summary["rows"] for p in r.get("problems") or []]
    if problems:
        lines += ["", "refused:"] + ["- %s" % p for p in problems]
    return "\n".join(lines) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="slope_profiles", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--debug", help="directory holding the debug build's %s" % ARTIFACT)
    ap.add_argument("--release", help="directory holding the release build's %s" % ARTIFACT)
    ap.add_argument("--artifact", action="append", default=[],
                    metavar="PROFILE=DIR", help="a named artifact, repeatable")
    ap.add_argument("--out", default="memory/profiles")
    ap.add_argument("--text", action="store_true", help="human-readable lines")
    ap.add_argument("--compact", action="store_true", help="one JSON line")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "profiles.json"), payload)
        body = render(payload["summary"]) if payload.get("summary") else ""
        with open(os.path.join(out_dir, "summary.md"), "w") as f:
            f.write(body)
        if args.text:
            if body:
                print(body.rstrip())
            if payload.get("error"):
                print("refused: %s" % payload["error"])
        elif args.compact:
            print(json.dumps(payload, separators=(",", ":")))
        else:
            json.dump(payload, sys.stdout, indent=2)
            sys.stdout.write("\n")
        sys.exit(code)

    requested = []
    if args.debug:
        requested.append(("debug", args.debug))
    if args.release:
        requested.append(("release", args.release))
    for spec in args.artifact:
        name, _, path = spec.partition("=")
        if not path:
            finish({"ok": False, "error": "--artifact wants PROFILE=DIR, got %r" % spec,
                    "measured": 0}, 2)
        requested.append((name.strip(), path.strip()))
    if not requested:
        finish({"ok": False, "error": "no artifact given: nothing to compare",
                "measured": 0}, 2)

    rows, missing = [], []
    for name, path in requested:
        row = read_artifact(path)
        if row.get("error"):
            missing.append(row["error"])
            continue
        row["requested_as"] = name
        rows.append(row)

    summary = summarise(rows)
    payload = {"ok": not missing and not any(r.get("problems") for r in rows),
               "error": None, "summary": summary, "measured": summary["profiles"],
               "artifacts": {"json": os.path.join(args.out, "profiles.json"),
                             "summary": os.path.join(args.out, "summary.md")}}
    problems = missing + [p for r in rows for p in r.get("problems") or []]
    payload["error"] = problems[0] if len(problems) == 1 else (problems or None)
    if missing:
        finish(payload, 4)
    finish(payload, 0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
