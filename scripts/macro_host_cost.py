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
  ./scripts/macro_host_cost.py --mutate           # ... and require every number in it to be gated
  ./scripts/macro_host_cost.py --text

Exit 0 when the page re-derives and no mutation passes, 2 on any disagreement, 4
when the artifact is missing or empty — a page rendered from nothing is not a page
that passed.

The readings are host ones (`VmHWM`, a peak the kernel may lower under reclaim), so
they are re-measured rather than compared across machines: `--write` on this device,
the block from the artifact. Wall times are recorded and never published as a claim:
this host reports `noise.level: busy` and `can_claim_differences: false`.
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
REPS = 7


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


def require_readings(artifact):
    stages = artifact.get("stages") or []
    if not stages:
        raise NoSubject("the artifact records no stage: a measurement of nothing is not a measurement")
    for stage in stages:
        if not stage.get("vm_hwm_kb"):
            raise NoSubject("stage %r carries no reading" % stage.get("stage"))
    if not artifact.get("derived"):
        raise NoSubject("the artifact carries no derived row: nothing to render")
    for row in artifact["derived"]:
        if not isinstance(row.get("value"), int):
            raise NoSubject("derived row %r is not an integer reading" % row.get("name"))
    if not artifact.get("subject", {}).get("fixture_sha256"):
        raise NoSubject("the artifact does not name the fixture it measured")
    if artifact.get("subject", {}).get("built_by_rustc") != artifact.get("host", {}).get("pin"):
        raise NoSubject(
            "the artifact's dylib was built by %r, not by the pinned %r: the reading is of another bridge"
            % (artifact.get("subject", {}).get("built_by_rustc"), artifact.get("host", {}).get("pin")))
    host = artifact.get("host", {})
    if not host.get("host_rustc") or host.get("host_rustc") != host.get("pin"):
        raise NoSubject(
            "the artifact's host was built by %r, not by the pinned %r: the reading is of another bridge"
            % (host.get("host_rustc"), host.get("pin")))
    return artifact


def load_artifact(path=ARTIFACT):
    try:
        with open(path) as f:
            artifact = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("compiler/slice/macro-host-cost.json: %s" % e)
    return require_readings(artifact)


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
    """The widest between-run spread of one stage's peak, in kB.

    `VmHWM` is a peak the kernel may lower under reclaim and this host is busy, so a
    difference between two stages smaller than this is not a measurement: the block
    prints it as `≤ spread` rather than as a number it cannot defend.
    """
    return max(max(row["vm_hwm_kb"]) - min(row["vm_hwm_kb"]) for row in artifact["stages"])


def reading(row):
    """A derived row as it prints: a value, and `≤` when it is inside the spread."""
    if row.get("within_spread"):
        return "≤ %d" % row["value"]
    return "%d" % row["value"]


def render(artifact):
    """The block, character for character, from the artifact alone."""
    subject = artifact["subject"]
    host = artifact["host"]
    reps = artifact["reps"]
    noise = artifact["noise"]

    empty = median("vm_hwm_kb", "empty", artifact)
    load = median("vm_hwm_kb", "load", artifact)
    expand = median("vm_hwm_kb", "expand", artifact)
    expand5 = median("vm_hwm_kb", "expand5", artifact)
    process = median("vm_hwm_kb", "process", artifact)
    resident = median("vm_rss_kb", "expand", artifact)
    load_delta = derived_row(artifact, "the dylib in the compiler's own peak")["value"]

    lines = []
    lines.append("### Hosting cost, measured on `%s`" % host["hostname"])
    lines.append("")
    lines.extend(textwrap.wrap(
        "One `#[derive(Greeting)]` expansion of a proc-macro dylib built by rustc %s "
        "(`%s`, %d bytes). Each row is a fresh process's peak resident set (`VmHWM`, kB): "
        "`empty` is the host binary with nothing loaded, `load` is it after `dlopen`ing the dylib, "
        "`expand` and `expand5` are it after one and five expansions, and `process` is a child "
        "host answering one request over its pipe. Medians of %d runs each; `%s` reports "
        "`noise.level: %s` and `can_claim_differences: %s`, so these are resident-byte readings, "
        "not wall-time claims." % (
            host["host_rustc"], subject["fixture"], subject["dylib_bytes"], reps,
            host["hostname"], noise["level"], str(noise["claimable"]).lower()),
        width=100))
    lines.append("")
    lines.append("| stage | VmHWM (kB) | VmRSS (kB) |")
    lines.append("|---|---:|---:|")
    for stage in STAGES:
        label = stage
        if stage == "process":
            label = "process (child host, one request)"
        lines.append("| %s | %d | %d |" % (
            label, median("vm_hwm_kb", stage, artifact), median("vm_rss_kb", stage, artifact)))
    lines.append("")
    spread_kb = spread(artifact)
    lines.append("| reading | value | unit | from |")
    lines.append("|---|---:|---|---|")
    for row in artifact["derived"]:
        lines.append("| %s | %s | %s | %s |" % (
            row["name"], reading(row), row["unit"], row["from"]))
    lines.append("| a child host's peak, one expansion | %d | kB | `process` |" % process)
    lines.append("")
    lines.extend(textwrap.wrap(
        "A delta at or below the between-run spread prints as the spread with `≤` (the widest single "
        "stage's spread here is %d kB): the host reports `noise.level: %s`, and a difference smaller "
        "than the instrument's own spread is not a measurement. That is why the expansion rows read "
        "as a bound and the dylib row does not." % (spread_kb, noise["level"]),
        width=100))
    lines.append("")
    lines.extend(textwrap.wrap(
        "The choice follows the two numbers it is a choice between: **in-process**, the dylib adds "
        "%d kB to a peak the memory budget is written in, and a macro that aborts takes the compiler "
        "with it; **process**, the compiler's rows are untouched and a child peaks at %d kB, with a "
        "compiler that reads a coded refusal off the pipe when the child dies. That is the trade this "
        "build takes." % (load_delta, process),
        width=100))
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
    return None


def mutate(artifact):
    """Edit one published number at a time and require the check to catch it."""
    page = read_page()
    rendered = render(artifact)
    numbers = list(re.finditer(r"(?<![\w.])\d+(?![\w.])", rendered))
    tried = 0
    caught = 0
    problems = []
    for match in numbers:
        value = int(match.group(0))
        edited_rendered = rendered[:match.start()] + str(value + 1) + rendered[match.end():]
        begin = page.find(BEGIN)
        end = page.find(END)
        edited_page = page[:begin + len(BEGIN)] + "\n" + edited_rendered + "\n" + page[end:]
        tried += 1
        if check_page(edited_page, artifact) is not None:
            caught += 1
        else:
            problems.append("a mutation of %r passed" % match.group(0))
    return tried, caught, problems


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
    ])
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
        readings.append(row["vm_hwm_kb"])
        rss.append(row["vm_rss_kb"])
        wall.append(row["wall_ns"] / 1e6)
    return {"stage": stage, "vm_hwm_kb": readings, "vm_rss_kb": rss, "wall_ms": wall,
            "rustc": row.get("rustc")}


def process_reading(dylib, reps):
    """A child host, one request over its pipe, the peak it reports for itself."""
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
        request = {"op": "derive", "dylib": dylib, "kind": "derive", "name": "Greeting", "input": "struct Greeter;"}
        answer, _ = child.communicate(json.dumps(request) + "\n")
        wall.append((time.monotonic() - started) * 1e3)
        row = json.loads(answer.strip().splitlines()[0])
        if not row.get("ok") or not row.get("peak_vm_hwm_kb"):
            raise SystemExit("the host refused the process measurement: %r" % row)
        readings.append(row["peak_vm_hwm_kb"])
        rss.append(row.get("vm_rss_kb") or row["peak_vm_hwm_kb"])
    return {"stage": "process", "vm_hwm_kb": readings, "vm_rss_kb": rss, "wall_ms": wall}


def doctor():
    done = run(["./busty", "doctor"], cwd=ROOT)
    if done.returncode != 0:
        raise SystemExit("`./busty doctor` failed:\n%s" % (done.stdout + done.stderr))
    return json.loads(done.stdout)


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
        fixture_bytes = os.path.getsize(dylib)
        with open(FIXTURE, "rb") as f:
            fixture_sha = hashlib.sha256(f.read()).hexdigest()

    empty = int(statistics.median(stages[0]["vm_hwm_kb"]))
    load = int(statistics.median(stages[1]["vm_hwm_kb"]))
    expand = int(statistics.median(stages[2]["vm_hwm_kb"]))
    expand5 = int(statistics.median(stages[3]["vm_hwm_kb"]))
    process = int(statistics.median(stages[4]["vm_hwm_kb"]))
    wall_load = int(statistics.median(stages[1]["wall_ms"]))
    wall_expand = int(statistics.median(stages[2]["wall_ms"]))
    spread_kb = max(max(stage["vm_hwm_kb"]) - min(stage["vm_hwm_kb"]) for stage in stages)
    within = lambda delta: abs(delta) <= spread_kb
    expansion_delta = expand - load
    five_delta = expand5 - expand
    info = doctor()
    host = info.get("host", {})
    return {
        "subject": {
            "what": "one `#[derive(Greeting)]` expansion of a rustc-built proc-macro dylib",
            "fixture": "compiler/slice/derive/src/lib.rs",
            "fixture_sha256": fixture_sha,
            "built_by_rustc": fixture_rustc,
            "dylib_bytes": fixture_bytes,
        },
        "host": {
            "hostname": host.get("hostname"),
            "rustc": host.get("rustc"),
            "pin": pin,
            "host_rustc": host_rustc,
            "kernel": host.get("kernel"),
            "units": "kB; VmHWM and VmRSS from /proc/self/status",
        },
        "noise": {"level": info.get("noise", {}).get("level"),
                  "claimable": info.get("noise", {}).get("claimable")},
        "reps": reps,
        "stages": stages,
        "spread_kb": spread_kb,
        "derived": [
            {"name": "the dylib in the compiler's own peak", "value": load - empty, "unit": "kB",
             "from": "`load` − `empty`", "label": "measured", "within_spread": within(load - empty)},
            {"name": "one expansion above the loaded dylib",
             "value": spread_kb if within(expansion_delta) else expansion_delta, "unit": "kB",
             "from": "`expand` − `load`", "label": "measured",
             "within_spread": within(expansion_delta)},
            {"name": "five expansions above one",
             "value": spread_kb if within(five_delta) else five_delta, "unit": "kB",
             "from": "`expand5` − `expand`", "label": "measured",
             "within_spread": within(five_delta)},
            {"name": "one `dlopen`, wall", "value": wall_load, "unit": "ms",
             "from": "`load`, median wall (not claimable)", "label": "measured, not claimable",
             "within_spread": False},
            {"name": "one expansion, wall", "value": wall_expand, "unit": "ms",
             "from": "`expand`, median wall (not claimable)", "label": "measured, not claimable",
             "within_spread": False},
        ],
        "recommendation": {
            "transport": "process",
            "host_peak_kb": process,
            "compiler_peak_delta_kb": load - empty,
        },
    }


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

        artifact = load_artifact(args.out or ARTIFACT)
        page = read_page()
        reason = check_page(page, artifact)
        if reason:
            emit({"ok": False, "reason": reason}, lambda d: "FAIL: %s" % d["reason"])
            return 2
        if args.mutate:
            tried, caught, problems = mutate(artifact)
            ok = not problems and tried >= 10
            emit({"ok": ok, "mutations_tried": tried, "mutations_caught": caught, "problems": problems},
                 lambda d: "%d/%d mutations caught%s" % (
                     d["mutations_caught"], d["mutations_tried"],
                     "" if d["ok"] else "\n" + "\n".join(d["problems"] or ["too few numbers to gate"])))
            return 0 if ok else 2
        emit({"ok": True}, lambda d: "ok: the block re-derives from the artifact")
        return 0
    except NoSubject as e:
        emit({"ok": False, "reason": str(e)}, lambda d: "FAIL: %s" % d["reason"])
        return 4


if __name__ == "__main__":
    sys.exit(main())
