#!/usr/bin/env python3
"""Re-derive the codegen report's published block from its artifacts.

The block in `experiments/codegen-1m/README.md` is rendered by
`scripts/codegen_split.py`, never written by hand. This script reads the evidence
artifacts, recomputes every figure in that block through the driver's own
`split_block`, `shape_block` and `_duplication`, and compares the rendering with
the one the README carries, character for character. A value, a unit or a basis
that drifts fails and prints the diff.

It also checks each artifact against itself: the `split` and `shape` blocks
stored in an artifact must equal the ones its own arms re-derive, so arithmetic
that moves cannot pass behind a stale artifact.

    ./scripts/check_codegen_claims.py --text
    ./scripts/check_codegen_claims.py --artifact /tmp/cg/codegen-split.json --readme /tmp/x.md

Exit 0 every published number re-derives, 2 on drift or a missing artifact. One
JSON object on stdout unless `--text`.
"""

import argparse
import difflib
import importlib.util
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BEGIN = ("<!-- codegen-split:claims (rendered from the evidence artifacts by "
         "scripts/codegen_split.py; re-derived and compared by "
         "scripts/check_codegen_claims.py) -->")
END = "<!-- /codegen-split:claims -->"
DEFAULT_ARTIFACTS = ("experiments/codegen-1m/evidence/100k-500k.json",
                     "experiments/codegen-1m/evidence/250k.json",
                     "experiments/codegen-1m/evidence/1m.json")
CONTROL = "experiments/codegen-1m/evidence/plain-1m.json"
DEFAULT_README = "experiments/codegen-1m/README.md"


def driver():
    spec = importlib.util.spec_from_file_location(
        "codegen_split_driver", os.path.join(ROOT, "scripts", "codegen_split.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def block(text: str):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def merged(artifacts) -> dict:
    """One payload from several artifacts: every rung, newest artifact wins."""
    out = {"tiers": {}, "gate": {"ok": True, "failures": []}}
    for path, data in artifacts:
        for tier, parts in (data.get("tiers") or {}).items():
            parts = dict(parts)
            parts["artifact"] = os.path.relpath(path, ROOT) if os.path.isabs(path) else path
            out["tiers"][tier] = parts
        for failure in (data.get("gate") or {}).get("failures") or []:
            out["gate"]["failures"].append(f"{path}: {failure}")
    out["gate"]["ok"] = not out["gate"]["failures"]
    return out


def stored_vs_derived(payload: dict, mod) -> list:
    """Each artifact's stored split/shape must equal what its own arms derive."""
    problems = []
    for tier, parts in (payload.get("tiers") or {}).items():
        arms = parts.get("arms") or {}
        if not arms:
            problems.append(f"{tier}: no arms in the artifact")
            continue
        for key, fn in (("split", mod.split_block), ("shape", mod.shape_block),
                        ("duplication", mod._duplication)):
            derived = fn(arms)
            stored = parts.get(key) or {}
            for field, value in derived.items():
                if isinstance(value, (int, float)) and stored.get(field) != value:
                    problems.append(f"{tier}.{key}.{field}: stored {stored.get(field)} "
                                    f"derived {value}")
    return problems


def control_block(text: str):
    begin = "<!-- codegen-split:control"
    start = text.find(begin)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find("<!-- /codegen-split:control -->", start)
    if end < 0:
        return None
    return start, end


def _mb(value):
    return "%.1f" % (value / 1024)


def prose_problems(text: str, payload: dict) -> list:
    """The sentence that states the split share, checked against the same rows.

    The block is re-rendered character for character, but the prose sentence beside
    it is typed, and D-14 lived there: a numerator from one arm beside another
    arm's increment. So the two denominators the sentence names are read back out
    and compared to the artifact they must come from. A reworded sentence fails
    here rather than passing unchecked — if the wording moves, the check moves with
    it.
    """
    flat = " ".join(text.split())
    tier = (payload.get("tiers") or {}).get("1m") or {}
    dup, split = tier.get("duplication") or {}, tier.get("split") or {}
    states = "16-way split's duplication" in flat
    if not dup.get("split_cost_mb") or not dup.get("cgu16_ir_increment_kb") \
            or not split.get("ir_build_increment_kb"):
        return ["the page states the split share but no 1m duplication/increment row "
                "is in the artifacts it must be rendered from"] if states else []
    problems = []
    import re
    sentence = re.search(
        r"the 16-way split's duplication is \*\*[\d.]+%\*\* of the one-worker increment "
        r"it is measured on — ([\d,.]+) MB of \*\*([\d,.]+) MB\*\*", flat)
    if not sentence:
        problems.append("the prose no longer states the split share with its own "
                        "denominator, so a moved denominator would ship unchecked")
    else:
        got = [float(v.replace(",", "")) for v in sentence.groups()]
        want = [dup["split_cost_mb"], float(_mb(dup["cgu16_ir_increment_kb"]))]
        if got != want:
            problems.append("the prose states the split share as %s MB of %s MB; the "
                            "artifact's one-worker row is %s MB of %s MB"
                            % ("{:,.1f}".format(got[0]), "{:,.1f}".format(got[1]),
                               "{:,.1f}".format(want[0]), "{:,.1f}".format(want[1])))
    four = re.search(r"four-worker `cgu16-t4` arm's increment \(([\d,.]+) MB at 1M\)",
                     flat)
    if not four:
        problems.append("the prose no longer names the four-worker increment it is not "
                        "a share of, so the two arms' numbers can merge again")
    elif float(four.group(1).replace(",", "")) != float(_mb(split["ir_build_increment_kb"])):
        problems.append("the prose calls %s MB the four-worker arm's increment; the "
                        "artifact's is %s MB"
                        % (four.group(1),
                           "{:,.1f}".format(float(_mb(split["ir_build_increment_kb"])))))
    return problems


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_codegen_claims", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--artifact", action="append",
                    help=f"an evidence artifact (default: {', '.join(DEFAULT_ARTIFACTS)})")
    ap.add_argument("--readme", default=DEFAULT_README)
    ap.add_argument("--control", default=CONTROL, help="the plain-instrument record")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    paths = args.artifact or [os.path.join(ROOT, p) for p in DEFAULT_ARTIFACTS]
    loaded = []
    for path in paths:
        try:
            with open(path) as f:
                loaded.append((path, json.load(f)))
        except (OSError, ValueError) as exc:
            payload = {"ok": False, "error": f"{path}: {exc}"}
            print(json.dumps(payload) if not args.text else f"error: {payload['error']}")
            return 2
    payload = merged(loaded)
    try:
        with open(args.readme) as f:
            text = f.read()
    except OSError as exc:
        print(json.dumps({"ok": False, "error": str(exc)}))
        return 2
    mod = driver()
    span = block(text)
    problems = stored_vs_derived(payload, mod)
    problems += prose_problems(text, payload)
    # The control block is a published block too: it is re-rendered from the
    # plain run and the instrumented 1M arms, and compared character for character.
    control_span = control_block(text)
    try:
        plain = json.load(open(os.path.join(ROOT, args.control)
                               if not os.path.isabs(args.control) else args.control))
    except (OSError, ValueError) as exc:
        problems.append(f"{CONTROL}: {exc}")
        plain = None
    if control_span and plain is not None:
        rendered_control = mod.render_control(plain, payload)
        published_control = text[control_span[0]:control_span[1]]
        if published_control != rendered_control:
            problems.append("".join(difflib.unified_diff(
                published_control.splitlines(True), rendered_control.splitlines(True),
                fromfile="README control block", tofile="derived from the control run")))
        control_tree = (plain.get("fingerprint") or {}).get("sha256")
        rung_tree = (((payload.get("tiers") or {}).get("1m") or {})
                     .get("fingerprint") or {}).get("sha256")
        if control_tree and rung_tree and control_tree != rung_tree:
            problems.append(f"the control run and the 1M rung measured different trees "
                            f"({control_tree} vs {rung_tree})")
    elif plain is None:
        pass
    elif not control_span:
        problems.append(f"{args.readme} carries no control block")
    rendered = mod.render_claims(payload)
    if not span:
        # A missing block is a failure of the document, not a reason to stop
        # checking: the control block beside it may still be published.
        problems.append(f"{args.readme} carries no claims block")
        published = None
    else:
        published = text[span[0]:span[1]]
    if published is not None and published != rendered:
        diff = "".join(difflib.unified_diff(
            published.splitlines(True), rendered.splitlines(True),
            fromfile="README block", tofile="derived from artifacts"))
        problems.append(diff)
    result = {"ok": not problems, "artifacts": [p for p, _ in loaded],
              "rungs": list((payload.get("tiers") or {}).keys()),
              "problems": problems}
    if args.text:
        print("ok" if result["ok"] else "\n\n".join(result["problems"]))
    else:
        print(json.dumps(result, indent=2))
    return 0 if result["ok"] else 2


if __name__ == "__main__":
    sys.exit(main())
