#!/usr/bin/env python3
"""Re-derive every published number from the artifact and fail on any drift.

The README's real-source section is rendered, not written: `scripts/real_source.py`
owns the arithmetic and `claims_markdown` owns the prose, so a number can only be
right when both agree with `real-source.json`. This script reads the artifact,
recomputes every figure through the same `decide()`, renders the section again,
and compares it to the one the README carries between its markers, character for
character. A value, a unit or a basis that drifts fails the run and prints the
diff, which is the only way seven numeric defects in two reports stop being
review's work.

It also re-checks the artifact against itself: the fits, totals and the two
`ok_*` results stored in it have to equal the ones this run derives from its
points, so a change to the arithmetic cannot pass with a stale artifact.

  ./scripts/check_claims.py --artifact memory/real/real-source.json

Exit 0 when every published number re-derives, 2 on any disagreement or an
unreadable artifact. One JSON object on stdout unless `--text`.
"""

import argparse
import difflib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import real_source  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

BEGIN = ("<!-- real-source:claims (rendered from real-source.json by "
         "scripts/real_source.py; re-derived and compared by scripts/check_claims.py) -->")
END = "<!-- /real-source:claims -->"


def block(text):
    """(start, end) of the claims block, or None when the README has no block."""
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def stored_vs_derived(stored, derived):
    """Every fit total and every gate, the artifact's own claim against ours."""
    out = []
    for name in ("real", "tier"):
        for shape in real_source.SHAPES:
            was = ((stored.get("fits") or {}).get(name) or {}).get(shape) or []
            now = ((derived.get("fits") or {}).get(name) or {}).get(shape) or []
            for a, b in zip(was, now):
                if a.get("basis") != b.get("basis"):
                    out.append(f"{name}/{shape}: stored basis {a.get('basis')}, "
                               f"derived {b.get('basis')}")
                    continue
                if a.get("reading") != b.get("reading"):
                    out.append(f"{name}/{shape} on the {a.get('basis')} basis: stored reading "
                               f"{a.get('reading')}, derived {b.get('reading')} from the "
                               f"artifact's own points")
                if a.get("total_mb") != b.get("total_mb"):
                    out.append(f"{name}/{shape} on the {a.get('basis')} basis: stored "
                               f"{a.get('total_mb')} MB, derived {b.get('total_mb')} MB from "
                               f"the artifact's own points")
                for key in ("hir_committed_mb", "hir_live_mb", "total_live_mb",
                            "metadata_index_mb", "extrapolation_factor"):
                    if a.get(key) != b.get(key):
                        out.append(f"{name}/{shape} {key} on the {a.get('basis')} basis: "
                                   f"stored {a.get(key)}, derived {b.get(key)} from the "
                                   f"artifact's own points")
                if a.get("model") != b.get("model"):
                    out.append(f"{name}/{shape} model on the {a.get('basis')} basis: stored "
                               f"{a.get('model')!r}, derived {b.get('model')!r}")
                if a.get("row_bytes") != b.get("row_bytes"):
                    out.append(f"{name}/{shape} row_bytes on the {a.get('basis')} basis: the "
                               f"stored live/reserved pairs differ from the ones this run reads "
                               f"out of the points")
                was_test = a.get("backtest") or {}
                now_test = b.get("backtest") or {}
                for model in ("through_origin", "with_intercept"):
                    for row in ("total_mb", "hir_committed_mb", "hir_live_mb"):
                        if (was_test.get(model) or {}).get(row) != (now_test.get(model) or {}).get(row):
                            out.append(f"{name}/{shape} backtest {model}/{row}: stored "
                                       f"{(was_test.get(model) or {}).get(row)}, derived "
                                       f"{(now_test.get(model) or {}).get(row)}")
            if len(was) != len(now):
                out.append(f"{name}/{shape}: stored {len(was)} fits, derived {len(now)}")
    for key in ("ok_real", "ok_tier", "ok_tier_slack", "tier_gate", "real_gate"):
        if stored.get(key) != derived.get(key):
            out.append(f"{key}: stored {stored.get(key)}, derived {derived.get(key)}")
    was_rungs = stored.get("rungs") or {}
    now_rungs = derived.get("rungs") or {}
    if was_rungs != now_rungs:
        out.append(f"rungs: stored {was_rungs}, derived {now_rungs}")
    was_slack = stored.get("hir_slack") or {}
    now_slack = derived.get("hir_slack") or {}
    if was_slack.get("ceiling_pct") != now_slack.get("ceiling_pct"):
        out.append(f"hir_slack ceiling: stored {was_slack.get('ceiling_pct')}, "
                   f"derived {now_slack.get('ceiling_pct')}")
    was_points = {row.get("label"): row for row in was_slack.get("points") or []}
    for row in now_slack.get("points") or []:
        was_row = was_points.pop(row.get("label"), None)
        if was_row is None:
            out.append(f"hir_slack: the artifact has no row for {row.get('label')}")
            continue
        for key in ("hir_len_bytes", "hir_capacity_bytes", "hir_slack_pct", "ok"):
            if was_row.get(key) != row.get(key):
                out.append(f"hir_slack {row.get('label')} {key}: stored "
                           f"{was_row.get(key)}, derived {row.get(key)}")
    for label in was_points:
        out.append(f"hir_slack: the artifact's {label} row is not in this run's points")
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_claims", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--artifact", default=os.path.join(ROOT, "memory", "real",
                                                       "real-source.json"))
    ap.add_argument("--readme", default=os.path.join(ROOT, "experiments", "flat-store",
                                                     "README.md"))
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    def done(payload, code):
        if args.text:
            for line in payload.pop("lines", []):
                print(line)
            if payload.get("error"):
                print(f"**error** {payload['error']}")
        else:
            json.dump(payload, sys.stdout, indent=2)
            sys.stdout.write("\n")
        sys.exit(code)

    try:
        with open(args.artifact) as f:
            artifact = json.load(f)
    except (OSError, json.JSONDecodeError) as exc:
        done({"ok": False, "error": f"cannot read the artifact: {args.artifact}: {exc}"}, 2)
    measured = artifact.get("points") or []
    metadata = artifact.get("metadata") or {}
    if len(measured) < 2 or not (metadata.get("bases") or {}):
        done({"ok": False,
              "error": f"{args.artifact} holds no points or no metadata bases, so it carries "
                       f"no number this script can re-derive"}, 2)

    ceiling = artifact.get("ceiling_mb") or real_source.BUDGET_MB
    derived = real_source.decide(measured, metadata, ceiling)["verdict"]

    problems = stored_vs_derived(artifact.get("verdict") or {}, derived)

    rendered = real_source.claims_markdown({"verdict": derived, "metadata": metadata})
    try:
        with open(args.readme) as f:
            readme = f.read()
    except OSError as exc:
        done({"ok": False, "error": f"cannot read the README: {args.readme}: {exc}"}, 2)
    span = block(readme)
    if span is None:
        problems.append(f"{args.readme} carries no real-source claims block: the markers "
                        f"`{BEGIN}` and `{END}` have to bracket the section")
        published, diff = "", []
    else:
        published = readme[span[0]:span[1]].strip("\n")
        wanted = rendered.strip("\n")
        diff = [line for line in difflib.unified_diff(
            wanted.splitlines(), published.splitlines(),
            fromfile=f"re-derived from {os.path.relpath(args.artifact, ROOT)}",
            tofile=os.path.relpath(args.readme, ROOT), lineterm="")
        ] if wanted != published else []
        if diff:
            problems.append("the README's real-source section does not match the artifact "
                            "re-derivation; each line below is a published number that moved")

    payload = {
        "ok": not problems,
        "artifact": os.path.relpath(args.artifact, ROOT),
        "readme": os.path.relpath(args.readme, ROOT),
        "points": len(measured),
        "ok_real": derived.get("ok_real"),
        "ok_tier": derived.get("ok_tier"),
        "tier_gate": derived.get("tier_gate"),
        "claims_lines": len(rendered.splitlines()),
        "failed": problems,
        "lines": [f"**{p}**" for p in problems] + ["```diff", *diff, "```"] if diff else problems,
    }
    if problems:
        if not diff:
            payload["lines"] = problems
        done(payload, 2)
    done(payload, 0)


if __name__ == "__main__":
    main()
