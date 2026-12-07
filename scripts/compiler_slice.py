#!/usr/bin/env python3
"""Measure the compiler's first working slice, and render its README block.

The slice is `compiler/slice/hello`: one file, `fn main() { println!("hello"); }`,
built the way any crate is built — `cargo build` with `RUSTC` naming `bustyc`. What
this script produces is not a benchmark result and says so: at one line the
phase stamps are the process floor of a debug build. They are here because the
instrument has to exist before the compiler is big enough to need it, and because
a phase that starts retaining more than its budget shows up on its own row on the
commit that adds the retention.

  ./scripts/compiler_slice.py --write        # measure, write the artifact, render the page
  ./scripts/compiler_slice.py                # check the committed page against the artifact
  ./scripts/compiler_slice.py --check
  ./scripts/compiler_slice.py --mutate       # ... and require every number in it to be gated
  ./scripts/compiler_slice.py --measure      # measure only, one JSON object on stdout
  ./scripts/compiler_slice.py --text

Exit 0 when the page re-derives and no mutation passes, 2 on any disagreement, 4
when the artifact is missing or empty — a page rendered from nothing is not a page
that passed.

The check never rebuilds. The artifact is what a run wrote; the check re-renders
the block from it and fails on a single character of drift, so no number in the
block can be typed by hand. Values are host readings (`VmHWM`, a peak the kernel
may lower under reclaim), so they are re-measured rather than compared across
machines: `--write` on this device, the block from the artifact.
"""

import argparse
import glob
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PAGE = os.path.join(ROOT, "README.md")
ARTIFACT = os.path.join(ROOT, "compiler", "slice", "phase-stamps.json")
FIXTURE = os.path.join(ROOT, "compiler", "slice", "hello")
BUSTYC = os.path.join(ROOT, "compiler", "target", "debug", "bustyc")

BEGIN = "<!-- compiler-slice:phase-stamps (rendered from compiler/slice/phase-stamps.json by scripts/compiler_slice.py) -->"
END = "<!-- /compiler-slice:phase-stamps -->"

# The driver's documented order (`busty_driver::PHASE_ORDER`), spelled out so the
# check compares the artifact against the document rather than against itself.
PHASES = ["parse", "expand", "lower", "resolve", "coherence", "typeck", "mir",
          "borrowck", "mono", "codegen", "link"]


class NoSubject(Exception):
    """The artifact a block is rendered from is missing, empty or short: fail."""


def require_stamps(stamps, path=ARTIFACT):
    """A run that stamped nothing measured nothing, whichever path reads it."""
    if not stamps:
        raise NoSubject("%s carries no phase stamp: a measurement of no phase is not a measurement" % path)
    return stamps


def load_artifact(path=ARTIFACT):
    try:
        with open(path) as f:
            artifact = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("%s: %s" % (path, e))
    require_stamps(artifact.get("stamps"), path)
    if "subject" not in artifact or "program" not in artifact or "compiler" not in artifact:
        raise NoSubject("%s is missing its subject, program or compiler block" % path)
    for field in ("assembler", "cc"):
        if not artifact["compiler"].get(field):
            raise NoSubject("%s does not say which %s assembled or linked the run" % (path, field))
    # The block names its host; the readings are that host's process floor, so an
    # artifact without one publishes numbers with no place they came from.
    if not artifact.get("host"):
        raise NoSubject("%s does not say which host measured it" % path)
    return artifact


def render(artifact):
    """The block, character for character, from the artifact alone."""
    subject = artifact["subject"]
    program = artifact["program"]
    compiler = artifact["compiler"]
    stamps = artifact["stamps"]
    peak = max(stamp["vm_hwm_kb"] for stamp in stamps)
    lines = []
    lines.append("### The first slice: `fn main() { println!(\"hello\"); }`, through `RUSTC=`")
    lines.append("")
    lines.extend(textwrap.wrap(
        "`cargo build` with `RUSTC` naming `bustyc` compiles this crate, and the executable cargo "
        "hard-links prints `%s` and exits %d. Each row below is the kernel's peak resident set "
        "(`VmHWM`) at one phase boundary, read from `/proc/self/status` by the driver when the build "
        "is asked for `BUSTY_PHASE_STAMPS`: the instrument, on the phase order the design document "
        "fixes, from the first commit that runs a program. At one line these readings are the "
        "process floor of a debug build and are not a budget claim; `VmHWM` is a peak the kernel may "
        "lower under reclaim, so the series is printed beside the run's maximum rather than assumed "
        "monotone. The five per-item phases are stamped at the first item's boundary, because the "
        "pass fuses them per item."
        % (program["stdout"].rstrip("\n"), program["exit"]), width=100))
    lines.append("")
    lines.append("| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    for stamp in stamps:
        lines.append("| %s | %d | %d | %d | %d | %d |" % (
            stamp["phase"], stamp["vm_hwm_kb"], stamp["vm_rss_kb"],
            stamp["defs"], stamp["hir"], stamp["bodies"]))
    lines.append("")
    lines.extend(textwrap.wrap(
        "Peak over the run: **%d kB**; %d phases stamped once each, in the driver's order; the module "
        "was assembled by `%s` and the object linked by `%s`. The subject is `%s` at sha256 `%s`. "
        "Measured on the device `%s`, not in CI, and re-derived by `./scripts/compiler_slice.py` from "
        "`compiler/slice/phase-stamps.json`. A run writes that file and no one edits it, so no figure "
        "above is typed."
        % (peak, len(stamps), compiler["assembler"], compiler["cc"],
           subject["path"], subject["sha256"][:16], artifact["host"]), width=100))
    return "\n".join(lines)


def page_with(page, block):
    start = page.find(BEGIN)
    if start < 0:
        return None
    start += len(BEGIN)
    end = page.find(END, start)
    if end < 0:
        return None
    return page[:start] + "\n\n" + block + "\n\n" + page[end:]


def check(page_text, artifact):
    problems = []
    # The artifact names its subject; the fixture on disk is the subject. A digest
    # nothing re-derives is a published number tied to nothing, so a fake one would
    # pass every other rule in this file.
    subject = artifact["subject"]
    fixture = os.path.join(ROOT, "compiler", "slice", "hello", "src", "main.rs")
    try:
        with open(fixture, "rb") as f:
            bytes_on_disk = f.read()
    except OSError as e:
        raise NoSubject("compiler/slice/hello/src/main.rs: %s" % e)
    digest = hashlib.sha256(bytes_on_disk).hexdigest()
    if subject.get("sha256") != digest:
        problems.append("the artifact's subject sha256 is %r and the fixture on disk is %s"
                        % (subject.get("sha256"), digest))
    if subject.get("source") != bytes_on_disk.decode("utf-8", "replace"):
        problems.append("the artifact's subject source is not the fixture's bytes")
    if not (artifact["program"].get("stdout") or "").strip():
        problems.append("the artifact records no program output")
    order = [stamp["phase"] for stamp in artifact["stamps"]]
    if order != PHASES:
        problems.append("the artifact's phases are not the driver's documented order: %s" % order)
    empty = [stamp["phase"] for stamp in artifact["stamps"] if not stamp.get("vm_hwm_kb")]
    if empty:
        problems.append("these phases stamped no peak resident set: %s" % empty)
    # `vm_rss_kb` is its own reading and its own published number; a zero there is
    # an unstamped phase, not a phase that used no memory.
    unread = [stamp["phase"] for stamp in artifact["stamps"] if not stamp.get("vm_rss_kb")]
    if unread:
        problems.append("these phases stamped no resident set: %s" % unread)
    # The store's own shape across the run: lowering is where it fills, and nothing
    # after it adds a HIR row in this slice. A row that moves is a row someone
    # wrote by hand.
    lowered = artifact["stamps"][PHASES.index("lower")]
    if not (lowered.get("defs", 0) >= 1 and lowered.get("hir", 0) >= 1 and lowered.get("bodies", 0) >= 1):
        problems.append("the lower boundary lowered nothing: %r" % lowered)
    for stamp in artifact["stamps"][PHASES.index("lower"):]:
        if stamp.get("hir") != lowered.get("hir"):
            problems.append("%s holds %s HIR rows and lowering left %r"
                            % (stamp["phase"], stamp.get("hir"), lowered.get("hir")))
    for stamp in artifact["stamps"][:PHASES.index("lower")]:
        if stamp.get("defs", 0) or stamp.get("hir", 0):
            problems.append("%s already holds store rows, so the boundary is not a boundary" % stamp["phase"])
    block = render(artifact)
    expected = page_with(page_text, block)
    if expected is None:
        raise NoSubject("README.md has no compiler-slice block: `%s` and `%s` have to bracket it"
                        % (BEGIN, END))
    if expected == page_text:
        return problems
    import difflib
    diff = list(difflib.unified_diff(page_text.splitlines(), expected.splitlines(),
                                     "README.md", "rendered from the artifact", lineterm=""))
    return problems + ["the README's slice block does not re-derive from compiler/slice/phase-stamps.json"] + diff[:40]


def mutations(page_text):
    """Every integer the block publishes, one at a time, moved by one."""
    start = page_text.find(BEGIN)
    end = page_text.find(END, start)
    if start < 0 or end < 0:
        raise NoSubject("README.md has no compiler-slice block to mutate")
    block_start, block_end = start + len(BEGIN), end
    block = page_text[block_start:block_end]
    out = []
    for match in re.finditer(r"(?<![\w.])\d+(?![\w.])", block):
        moved = str(int(match.group(0)) + 1)
        mutated = page_text[:block_start] + block[:match.start()] + moved + block[match.end():] + page_text[block_end:]
        out.append((match.group(0), moved, mutated))
    return out


def measure():
    """Build the driver, build the slice through cargo, run it, read the stamps."""
    if not os.path.exists(BUSTYC):
        build = subprocess.run(["cargo", "build", "--manifest-path",
                                os.path.join(ROOT, "compiler", "Cargo.toml"), "-p", "busty-driver"],
                               capture_output=True, text=True)
        if build.returncode != 0:
            raise SystemExit("could not build bustyc:\n%s\n%s" % (build.stdout, build.stderr))
    if not os.path.exists(BUSTYC):
        raise NoSubject("no driver binary at compiler/target/debug/bustyc after a build")

    work = tempfile.mkdtemp(prefix="busty-slice-")
    stamps_path = os.path.join(work, "stamps.json")
    env = dict(os.environ)
    env.update({
        "RUSTC": BUSTYC,
        "CARGO_TARGET_DIR": os.path.join(work, "target"),
        "BUSTY_PHASE_STAMPS": stamps_path,
    })
    for unset in ("RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTC_BOOTSTRAP"):
        env.pop(unset, None)
    started = time.time()
    build = subprocess.run(["cargo", "build", "--offline"], cwd=FIXTURE, env=env,
                           capture_output=True, text=True)
    elapsed = time.time() - started
    if build.returncode != 0:
        raise NoSubject("cargo build of the slice failed with RUSTC=%s:\n%s\n%s"
                        % (BUSTYC, build.stdout, build.stderr))
    binary = os.path.join(env["CARGO_TARGET_DIR"], "debug", "hello")
    if not os.path.exists(binary):
        raise NoSubject("cargo reported success and wrote no binary at %s" % binary)
    ran = subprocess.run([binary], capture_output=True, text=True)
    if ran.returncode != 0 or ran.stdout != "hello\n":
        raise NoSubject("the fixture's binary printed %r and exited %d; the slice is 'hello' and 0"
                        % (ran.stdout, ran.returncode))

    try:
        with open(stamps_path) as f:
            stamps = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("the build wrote no stamps at %s: %s" % (stamps_path, e))
    # `--measure` is the CI step: a green measurement over an empty instrument is
    # the failure this repository's rules name first, so it is refused here too.
    require_stamps(stamps.get("stamps"))

    source_path = os.path.join(FIXTURE, "src", "main.rs")
    with open(source_path, "rb") as f:
        source_bytes = f.read()

    def version(*cmd):
        """The `<program> <release>` that runs, or `absent` — from its own output."""
        try:
            out = subprocess.run(cmd, capture_output=True, text=True)
        except OSError:
            return "absent"
        match = re.search(r"version\s+(\d+(?:\.\d+)*)", out.stdout or out.stderr or "")
        return "%s %s" % (os.path.basename(cmd[0]), match.group(1)) if match else "absent"

    def first_line(*cmd):
        try:
            out = subprocess.run(cmd, capture_output=True, text=True)
        except OSError:
            return "absent"
        lines = (out.stdout or out.stderr).strip().splitlines()
        return lines[0].strip() if lines else "absent"

    # The driver's own rule: `BUSTY_LLC` if it names one, else `llc` where it
    # exists, else `clang -x ir`. Mirrored rather than re-probed from PATH, so a
    # run that overrode the assembler publishes the one it used.
    forced = os.environ.get("BUSTY_LLC")
    if forced:
        assembler = version(forced, "--version")
    else:
        # The driver's whole search, in its order: `llc` on PATH (any version),
        # the toolchain's own /usr/lib/llvm-NN/bin/llc, then `clang -x ir`.
        candidates = ["llc"] + ["llc-%d" % n for n in range(23, 16, -1)]
        candidates += sorted(glob.glob("/usr/lib/llvm-*/bin/llc"), reverse=True)
        candidates += ["clang"] + ["clang-%d" % n for n in range(23, 16, -1)]
        assembler = "absent"
        for candidate in candidates:
            assembler = version(candidate, "--version")
            if assembler != "absent":
                break

    probe = subprocess.run([BUSTYC, "-vV"], capture_output=True, text=True).stdout.splitlines()
    llvm = next((line for line in probe if line.startswith("LLVM version:")), "LLVM version: absent")

    artifact = {
        "subject": {
            "crate": "hello",
            "path": "compiler/slice/hello/src/main.rs",
            "source": source_bytes.decode("utf-8", "replace"),
            "sha256": hashlib.sha256(source_bytes).hexdigest(),
        },
        "interface": "cargo build with RUSTC naming bustyc",
        "program": {"stdout": ran.stdout, "exit": ran.returncode},
        "compiler": {
            "version": stamps.get("version", "?"),
            "probe": probe[0] if probe else "absent",
            "llvm": "LLVM version: " + llvm.split()[-1],
            "cc": "cc",
            "cc_version": first_line("cc", "--version"),
            "assembler": assembler,
            "llc": version("llc", "--version"),
            "clang": version("clang", "--version"),
        },
        "host": platform.node(),
        "measured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "build_s": round(elapsed, 3),
        "notes": "VmHWM and VmRSS are kB readings from /proc/self/status at each phase boundary; "
                 "VmHWM is a peak the kernel may lower under reclaim. The five per-item phases "
                 "(typeck, mir, borrowck, mono, codegen) are stamped at the first item's boundary, "
                 "because the pass fuses them per item. A debug build of the driver compiling one "
                 "line: these are process-floor readings, not a budget claim.",
        "stamps": stamps.get("stamps", []),
    }
    shutil.rmtree(work, ignore_errors=True)
    return artifact


def report(ok, problems, artifact=None, mutations_caught=None, text=False, path=None):
    out = {"ok": ok, "problems": problems}
    if artifact is not None:
        out["artifact"] = os.path.relpath(path or ARTIFACT, ROOT)
        out["phases"] = [stamp["phase"] for stamp in artifact["stamps"]]
        out["peak_kb"] = max(stamp["vm_hwm_kb"] for stamp in artifact["stamps"])
    if mutations_caught is not None:
        out["mutations_caught"] = mutations_caught
    if text:
        print(("ok" if ok else "FAILED") + (" — " + "; ".join(problems[:3]) if problems else ""))
        if mutations_caught is not None:
            print("%d mutations, %d caught" % (mutations_caught[0], mutations_caught[1]))
        if not ok:
            for problem in problems[:40]:
                print(problem)
    else:
        print(json.dumps(out, indent=2))
    return 0 if ok else 2


def missing(problems, text):
    """Exit 4: the artifact a block renders from is absent, so nothing was checked."""
    report(False, problems, text=text)
    return 4


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", action="store_true", help="measure, write the artifact and render the page")
    ap.add_argument("--check", action="store_true", help="check the committed page against the artifact (default)")
    ap.add_argument("--mutate", action="store_true", help="check, then require every published number to be gated")
    ap.add_argument("--measure", action="store_true", help="measure only; one JSON object on stdout")
    ap.add_argument("--out", help="with --measure, write the measured artifact here instead of stdout")
    ap.add_argument("--artifact", default=ARTIFACT)
    ap.add_argument("--page", default=PAGE)
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    ap.add_argument("--json", action="store_true", help="one JSON object on stdout; the default")
    args = ap.parse_args(argv)

    try:
        if args.measure:
            artifact = measure()
            if args.out:
                with open(args.out, "w") as f:
                    json.dump(artifact, f, indent=2)
                    f.write("\n")
            else:
                print(json.dumps(artifact, indent=2))
            return 0
        if args.write:
            artifact = measure()
            os.makedirs(os.path.dirname(args.artifact), exist_ok=True)
            with open(args.artifact, "w") as f:
                json.dump(artifact, f, indent=2)
                f.write("\n")
            with open(args.page) as f:
                page = f.read()
            rendered = page_with(page, render(artifact))
            if rendered is None:
                return report(False, ["README.md has no compiler-slice block to write into"], text=args.text)
            with open(args.page, "w") as f:
                f.write(rendered)
            return report(True, [], artifact, text=args.text)

        artifact = load_artifact(args.artifact)
        with open(args.page) as f:
            page = f.read()
        problems = check(page, artifact)
        if problems:
            return report(False, problems, artifact, text=args.text, path=args.artifact)
        if args.mutate:
            tried = 0
            caught = 0
            escaped = []
            for old, new, mutated_page in mutations(page):
                tried += 1
                if check(mutated_page, artifact):
                    caught += 1
                else:
                    escaped.append("%s -> %s" % (old, new))
            if escaped:
                return report(False, ["a mutation of the block passed the check: %s" % ", ".join(escaped[:10])],
                              artifact, (tried, caught), text=args.text, path=args.artifact)
            if tried == 0:
                return report(False, ["the block publishes no number, so the check proves nothing"], artifact,
                              (0, 0), text=args.text, path=args.artifact)
            return report(True, [], artifact, (tried, caught), text=args.text, path=args.artifact)
        return report(True, [], artifact, text=args.text, path=args.artifact)
    except NoSubject as e:
        return missing([str(e)], args.text)
    except (KeyError, TypeError, ValueError) as e:
        # A truncated or hand-written artifact used to leave a traceback and exit 1;
        # a check that cannot read its subject is the documented 4, not a crash.
        return missing(["%s is not a readable artifact: %r" % (args.artifact, e)], args.text)


if __name__ == "__main__":
    sys.exit(main())
