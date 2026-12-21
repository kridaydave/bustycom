#!/usr/bin/env python3
"""The compiler's own image is the floor every rung stands on; this prices it per landing.

`portable:2k` reads 60% of its peak as the release binary's own text and rodata, and a compile enters
~96% of that image (`own_text_pages` 1056 of 1103 on the graded runner). So on the small rungs the ratio
is close to 1:1 with `.text + .rodata`, and every landing that adds code makes the 10x bar harder. The
floor is not a design constant that moves with the workload: between 15 Dec and 21 Dec the image grew
1.36 MB and `portable:2k` went from 7,520 kB / 11.93x to 8,860 kB / 9.96x, on the same host, with
`busty_typeck` alone adding 417 kB and no single landing a defect. Nothing in the repository priced that,
which is why it happened in silence (BUST-978).

What this measures. `size -A` over the release `bustc`, and the sum of the two sections a compile
actually enters: `.text` and `.rodata`. `.eh_frame` (597 kB) is mapped and *not* resident — the same
instrument that reads 1,056 of 1,103 text pages reads none of it — so it is deliberately not in the sum.

How a landing is judged, and why against a base rather than against a byte count. The absolute image
carries the checkout path (panic messages keep file names through `strip = "symbols"`), so the same tree
built in two directories differs by a few kB and an equality cap would fail on the path. The `memory`
lane already builds `origin/master` beside the branch for the straddle pairing, and it builds it on the
same runner with the same paths, so **the paired difference is the number**: what this branch adds to the
image that master's does not. That is also the ratchet the diet needs, and it needs no writer to turn it:
once a landing shrinks the image on master, the base of every later branch is that smaller image, so the
budget tightens by itself.

Committed beside the allowance is the recorded floor and the campaign's target, so a reader can see how
far the trunk is from the bar without measuring anything. A run with no base to pair against falls back
to the recorded floor with the tolerance build variance needs, and says so.

Exit 0 under budget, 2 over, 3 on a binary or a file this cannot read (never a verdict), 4 when `size`
is not installed.

  ./scripts/image_budget.py --check --bustc compiler/target/release/bustc \\
      --base /tmp/base-compiler/bustc --text
  ./scripts/image_budget.py --record --bustc compiler/target/release/bustc --as-writer
"""

import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FLOOR = os.path.join(ROOT, "compiler", "image-budget.json")

# The sections a compile enters. `.text` is the code and `.rodata` the prelude fragments, the message
# tables and the intrinsic names beside it; both are demand-faulted into the peak, and nothing else in
# the image is (see the module doc).
SECTIONS = (".text", ".rodata")

# The headroom a landing gets above the base built from `origin/master` on the same runner. Both numbers
# come from one host, so the only difference between them is the source this branch changed.
ALLOWANCE_BYTES = 4096

# The headroom when there is no base to pair against and the judge is the committed floor, which was
# recorded on a different host. The same source and the same pinned rustc read **5,412,001 B** on one
# 4-vCPU class and **5,414,993 B** on the graded runner: 2,992 B of path and `cc` variance that no change
# of ours put there. The fallback runs on the day a base build failed, which is exactly the day a phantom
# red costs the most, so it clears that delta with room rather than sitting 1 kB above it.
FALLBACK_BYTES = 8192

_SECTION = re.compile(r"^(\.\w[\w.]*)\s+(\d+)\s+(\d+)")


def die(code, message):
    print(json.dumps({"ok": False, "error": message}))
    sys.exit(code)


def measure(binary):
    """The image: `.text` + `.rodata` of `binary`, and the parts it is summed from."""
    if not os.path.isfile(binary):
        die(3, "no binary at %s" % binary)
    try:
        out = subprocess.run(["size", "-A", binary], capture_output=True, text=True, check=False)
    except FileNotFoundError:
        die(4, "`size` is not installed, so an image cannot be measured")
    if out.returncode != 0:
        die(3, "`size -A %s` exited %d: %s" % (binary, out.returncode, (out.stderr or out.stdout).strip()[:400]))
    rows, total = {}, None
    for line in out.stdout.splitlines():
        match = _SECTION.match(line.strip())
        if match:
            rows[match.group(1)] = int(match.group(2))
            continue
        fields = line.split()
        if fields[:1] == ["Total"] and len(fields) > 1 and fields[1].isdigit():
            total = int(fields[1])
    missing = [section for section in SECTIONS if section not in rows]
    if missing:
        die(3, "%s has no %s section, so this is not a release `bustc`" % (binary, " and no ".join(missing)))
    parts = {section: rows[section] for section in SECTIONS}
    return {"image": sum(parts.values()), "parts": parts, "file": total, "binary": os.path.abspath(binary)}


def floor_of(path=None):
    path = path or FLOOR
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, ValueError) as error:
        die(3, "no readable floor at %s: %s" % (path, error))


def record(measured, as_writer, reason):
    """Write the floor from this binary, for a landing that means to move it."""
    if not as_writer:
        die(3, "--record writes the committed floor and needs --as-writer, the flag a branch uses "
               "deliberately: an image budget edited by accident is a budget that does not bind")
    previous = None
    if os.path.exists(FLOOR):
        previous = floor_of().get("image")
    if previous is not None and measured["image"] > previous and not reason:
        die(3, "this binary's image is %d bytes and the recorded floor is %d: a landing that raises the "
               "budget must say why with --reason, because the budget only ratchets down as a diet lands"
               % (measured["image"], previous))
    payload = dict(floor_of()) if os.path.exists(FLOOR) else {}
    payload.update({
        "basis": "release bustc, `size -A` .text + .rodata: the image a compile enters",
        "image": measured["image"],
        "text": measured["parts"][".text"],
        "rodata": measured["parts"][".rodata"],
        "file": measured["file"],
        "recorded_by": "scripts/image_budget.py --record --as-writer",
    })
    if reason:
        payload["reason"] = reason
    with open(FLOOR, "w") as f:
        json.dump(payload, f, indent=2, sort_keys=True)
        f.write("\n")
    return payload


def waiver_for(floor, head_ref):
    """The bytes a named landing is excused, and why — never a wider tolerance.

    A landing that closes a wall sometimes cannot pay for itself in the same commit. The
    budget is paired, so a cut on the trunk does not repay it: an overage is absolute until
    the branch is cut or the raise is recorded. What is *not* allowed is widening
    `allowance_bytes`, because that would excuse every later landing too.

    So a waiver names a head **branch**, and applies only while that branch exists. A head
    sha cannot be the key: the commit that adds the waiver changes the head, so a sha written
    in the entry is never the sha the lane reads. The branch dies with the landing — it is
    deleted once squashed — and the next overage needs its own reason. The cap is the bytes
    the entry names, so a waiver cannot be reused as a general loosening by a branch that
    happens to share the name.
    """
    if not head_ref:
        return 0, None
    for entry in floor.get("waivers", []):
        if entry.get("ref") == head_ref:
            return int(entry.get("bytes", 0)), entry.get("reason")
    return 0, None


def check(head, base, head_ref=None):
    """Judge this tree's image against its base's, and against the recorded floor when there is none."""
    floor = floor_of()
    # `GITHUB_HEAD_REF` is set by the runner for every `pull_request` event, so a waiver
    # works without any workflow edit: the definition a `pull_request` run executes can be
    # the base branch's, and a waiver this file does not depend on the workflow to reach.
    head_ref = head_ref or os.environ.get("IMAGE_BUDGET_HEAD_REF") or os.environ.get("GITHUB_HEAD_REF")
    waived, waiver_reason = waiver_for(floor, head_ref)
    allowance = int(floor.get("allowance_bytes", ALLOWANCE_BYTES))
    fallback = int(floor.get("fallback_bytes", FALLBACK_BYTES))
    result = {
        "ok": True,
        "head": head,
        "base": base,
        "allowance_bytes": allowance,
        "waived_bytes": waived,
        "floor_image": floor.get("image"),
        "target_image": floor.get("target_image"),
    }
    if waived:
        result["allowed_bytes"] = allowance + waived
        result["waiver_reason"] = waiver_reason
    if base:
        grown = head["image"] - base["image"]
        result["growth_bytes"] = grown
        result["growth_text"] = head["parts"][".text"] - base["parts"][".text"]
        result["growth_rodata"] = head["parts"][".rodata"] - base["parts"][".rodata"]
        result["judged"] = "paired against the base built on this runner"
        if grown > allowance + waived:
            result["ok"] = False
            result["error"] = (
                "this tree's release image is %d bytes larger than its base's (%+d text, %+d rodata), and the "
                "budget for one landing is %d: 60%% of the 2k rung's peak is the compiler's own image and a "
                "compile enters ~96%% of it, so this much new code lowers every small rung's ratio. Cut it, or "
                "raise the budget deliberately with --record --as-writer --reason."
                % (grown, result["growth_text"], result["growth_rodata"], allowance))
            if waived:
                result["error"] += (
                    " This head holds a recorded waiver of %d B, so it was judged against %d."
                    % (waived, allowance + waived))
    else:
        recorded = floor.get("image")
        if not recorded:
            die(3, "no base was given and the floor records no image")
        grown = head["image"] - recorded
        result["growth_bytes"] = grown
        result["judged"] = "against the recorded floor, with no base to pair against"
        result["allowance_bytes"] = fallback
        if grown > fallback:
            result["ok"] = False
            result["error"] = (
                "this tree's release image is %d bytes and the recorded floor is %d, with no base to pair "
                "against: the fallback allows %d B for the cross-host delta the two were recorded on "
                "(5,414,993 - 5,412,001 = 2,992 B measured) and no more."
                % (head["image"], recorded, fallback))
    if result["ok"] and result.get("target_image"):
        result["to_target_bytes"] = head["image"] - result["target_image"]
    return result


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--bustc", required=True, help="the release bustc this tree built")
    ap.add_argument("--base", help="the release bustc built from origin/master on this runner")
    ap.add_argument("--check", action="store_true", help="judge this tree's image against its base (the default)")
    ap.add_argument("--record", action="store_true", help="write the committed floor from --bustc")
    ap.add_argument("--as-writer", action="store_true")
    ap.add_argument("--reason", help="why a landing raises the budget; required when it does")
    ap.add_argument("--head-ref", help="this head's branch, so a waiver written for one landing applies "
                                       "to that landing and no other (default: IMAGE_BUDGET_HEAD_REF)")
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)

    head = measure(args.bustc)
    if args.record:
        payload = record(head, args.as_writer, args.reason)
        print(json.dumps({"ok": True, "floor": payload}, indent=None if args.compact else 1))
        return 0
    # A base that was asked for and is not there is the lane's own build failing, not this tree's
    # fault: the fallback judges against the recorded floor and says which judge it used, so a
    # missing base cannot red a branch over a number nobody measured.
    base = measure(args.base) if args.base and os.path.isfile(args.base) else None
    result = check(head, base, args.head_ref)
    if args.base and base is None:
        result["base_absent"] = args.base
    if args.text:
        print("release image  .text %d + .rodata %d = %d B  (%s)"
              % (head["parts"][".text"], head["parts"][".rodata"], head["image"], head["binary"]))
        if base:
            print("base           .text %d + .rodata %d = %d B  (%s)"
                  % (base["parts"][".text"], base["parts"][".rodata"], base["image"], base["binary"]))
        print("this landing   %+d B against %s (budget %+d B)"
              % (result["growth_bytes"], "its base" if base else "the recorded floor", result["allowance_bytes"]))
        if result.get("waived_bytes"):
            print("waived         %+d B for this head, so %+d B allowed: %s"
                  % (result["waived_bytes"], result["allowed_bytes"], result.get("waiver_reason")))
        if "to_target_bytes" in result:
            print("to the target  %+d B (campaign target %d B)" % (result["to_target_bytes"], result["target_image"]))
        print(("under budget" if result["ok"] else "OVER BUDGET") + ": " + str(result.get("error") or "the image fits"))
    else:
        if args.compact:
            print(json.dumps(result, separators=(",", ":")))
        else:
            print(json.dumps(result, indent=1))
    return 0 if result["ok"] else 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
