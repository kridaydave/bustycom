#!/usr/bin/env python3
"""Measure the compiler's working slices, and render their README blocks.

Two subjects, one instrument:

- `hello` (`compiler/slice/hello`): `fn main() { println!("hello"); }`, the first
  slice — one program through `RUSTC=` to an executable that prints.
- `core` (`compiler/slice/core`): the language core — parameters, return types,
  typed and inferred locals, integer and float arithmetic, comparison, ordinary
  calls (recursive and cross-item), `if`/`else`, `while`, `loop`, early `return`,
  and on top of them a struct with an `impl` block, a tuple struct, an enum whose
  `match` binds a payload — as one program that computes and prints.

Both are built the way any crate is built — `cargo build` with `RUSTC` naming
`bustc` — and what this script produces is not a benchmark result and says so:
at a handful of lines the phase stamps are the process floor of a debug build.
They are here because the instrument has to exist before the compiler is big
enough to need it, and because a phase that starts retaining more than its budget
shows up on its own row on the commit that adds the retention.

  ./scripts/compiler_slice.py --write        # measure both, write the artifacts, render both blocks
  ./scripts/compiler_slice.py                # check the committed page against both artifacts
  ./scripts/compiler_slice.py --check
  ./scripts/compiler_slice.py --mutate       # ... and require every number in both blocks to be gated
  ./scripts/compiler_slice.py --measure      # measure both, one JSON object on stdout
  ./scripts/compiler_slice.py --measure --subject core --out core-stamps.json
  ./scripts/compiler_slice.py --text

Exit 0 when every page re-derives and no mutation passes, 2 on any disagreement,
4 when an artifact is missing or empty — a page rendered from nothing is not a
page that passed.

The check never rebuilds. An artifact is what a run wrote; the check re-renders
its block from it and fails on a single character of drift, so no number in a
block can be typed by hand. Values are host readings (`VmHWM`, a peak the kernel
may lower under reclaim), so they are re-measured rather than compared across
machines: `--write` on this device, the block from the artifact.
"""

import argparse
import dataclasses
import difflib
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
BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")

# The driver's documented order (`busty_driver::PHASE_ORDER`), spelled out so the
# check compares the artifact against the document rather than against itself.
PHASES = ["parse", "expand", "lower", "resolve", "coherence", "typeck", "mir",
          "borrowck", "mono", "codegen", "link"]


class NoSubject(Exception):
    """The artifact a block is rendered from is missing, empty or short: fail."""


@dataclasses.dataclass(frozen=True)
class Subject:
    """One measured program: where it is, what it is called, where its block goes."""

    name: str
    crate: str
    fixture: str
    artifact: str
    path: str
    heading: str
    intro: str
    begin: str
    end: str
    output_block: bool = False

    @property
    def fixture_dir(self):
        return os.path.join(ROOT, self.fixture)

    @property
    def artifact_path(self):
        return os.path.join(ROOT, self.artifact)


SUBJECTS = [
    Subject(
        name="hello",
        crate="hello",
        fixture="compiler/slice/hello",
        artifact="compiler/slice/phase-stamps.json",
        path="compiler/slice/hello/src/main.rs",
        heading='### The first slice: `fn main() { println!("hello"); }`, through `RUSTC=`',
        intro=(
            '`cargo build` with `RUSTC` naming `bustc` compiles this crate, and the executable cargo '
            'hard-links prints `{stdout}` and exits {exit}. Each row below is the kernel\'s peak resident set '
            '(`VmHWM`) at one phase boundary, read from `/proc/self/status` by the driver when the build '
            'is asked for `BUSTY_PHASE_STAMPS`: the instrument, on the phase order the design document '
            'fixes, from the first commit that runs a program. At one line these readings are the '
            'process floor of a debug build and are not a budget claim; `VmHWM` is a peak the kernel may '
            'lower under reclaim, so the series is printed beside the run\'s maximum rather than assumed '
            'monotone. The five per-item phases are stamped at the first item\'s boundary, because the '
            'pass fuses them per item.'
        ),
        begin="<!-- compiler-slice:phase-stamps (rendered from compiler/slice/phase-stamps.json by scripts/compiler_slice.py) -->",
        end="<!-- /compiler-slice:phase-stamps -->",
    ),
    Subject(
        name="core",
        crate="core",
        fixture="compiler/slice/core",
        artifact="compiler/slice/phase-stamps-core.json",
        path="compiler/slice/core/src/main.rs",
        heading="### The language core: structs, enums, `match`, inherent methods, on the arithmetic core",
        intro=(
            'The same interface on a program that is no longer one shape: the block above is what this '
            'crate prints and {exit} is what it exits, through `cargo build` with `RUSTC` naming `bustc`. '
            'It declares a named-field struct with an `impl` block whose methods take `&self`, `&mut self` '
            'and no receiver, a tuple struct read by index, and an enum whose `match` binds a payload and '
            'takes its other arm from `_`; and on that it still computes a greatest common divisor with a '
            '`while`, a Collatz chain with a `loop`, a Fibonacci number by recursion with an early '
            '`return`, and branches on a float comparison. Every row is the same instrument as the first '
            'slice\'s: '
            '`VmHWM` at one phase boundary, from `/proc/self/status`, with the store\'s counts beside '
            'it, so a phase that starts retaining more than its budget shows on its row rather than a year '
            'later in a profile. These are still process-floor readings of a debug build of a few dozen '
            'lines and are not a budget claim.'
        ),
        output_block=True,
        begin="<!-- compiler-core:phase-stamps (rendered from compiler/slice/phase-stamps-core.json by scripts/compiler_slice.py) -->",
        end="<!-- /compiler-core:phase-stamps -->",
    ),
]

BY_NAME = {subject.name: subject for subject in SUBJECTS}


def require_stamps(stamps, path):
    """A run that stamped nothing measured nothing, whichever path reads it."""
    if not stamps:
        raise NoSubject("%s carries no phase stamp: a measurement of no phase is not a measurement" % path)
    return stamps


def load_artifact(subject, path=None):
    try:
        with open(path or subject.artifact_path) as f:
            artifact = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("%s: %s" % (subject.artifact, e))
    require_stamps(artifact.get("stamps"), path or subject.artifact)
    if "subject" not in artifact or "program" not in artifact or "compiler" not in artifact:
        raise NoSubject("%s is missing its subject, program or compiler block" % subject.artifact)
    for field in ("assembler", "cc"):
        if not artifact["compiler"].get(field):
            raise NoSubject("%s does not say which %s assembled or linked the run" % (subject.artifact, field))
    # The block names its host; the readings are that host's process floor, so an
    # artifact without one publishes numbers with no place they came from.
    if not artifact.get("host"):
        raise NoSubject("%s does not say which host measured it" % (path or subject.artifact))
    return artifact


def render(subject, artifact):
    """The block, character for character, from the artifact alone."""
    program = artifact["program"]
    compiler = artifact["compiler"]
    stamps = artifact["stamps"]
    if not stamps:
        # A run that measured nothing is not a measurement, and there is no page to
        # render from it: refusing here is what stops an empty artifact from
        # publishing a block of zeroes.
        raise NoSubject("%s has no phase readings" % subject.artifact)
    peak = max(stamp["vm_hwm_kb"] for stamp in stamps)
    lines = []
    lines.append(subject.heading)
    lines.append("")
    if subject.output_block:
        # A program's output is printed as it printed, not reflowed into a
        # sentence: a line-per-line block is what a reader can diff against their
        # own run, and re-wrapping it would hide the line boundaries.
        lines.append("```text")
        lines.extend(program["stdout"].rstrip("\n").splitlines())
        lines.append("```")
        lines.append("")
    lines.extend(textwrap.wrap(
        subject.intro.format(stdout=program["stdout"].rstrip("\n"), exit=program["exit"]), width=100))
    lines.append("")
    # The clock columns appear only when the driver wrote them. An artifact measured
    # before `BUSTY_PHASE_STAMPS` carried a clock is a real measurement of memory and
    # no measurement of time, and a column of dashes would be a table claiming a
    # reading it does not have. The width of this table is therefore a property of the
    # artifact, and a re-measure adds the columns to every row at once: `us` is
    # microseconds from the run's start, `dur_us` (in brackets) the microseconds since
    # the previous boundary, taken around a boundary's own readings so no phase is
    # charged for an instrument.
    timed = any("dur_us" in stamp for stamp in stamps)
    if timed:
        lines.append("| phase | us (dur_us) | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |")
        lines.append("|---|---:|---:|---:|---:|---:|---:|")
        for stamp in stamps:
            lines.append("| %s | %d (%d) | %d | %d | %d | %d | %d |" % (
                stamp["phase"], stamp.get("us", 0), stamp["dur_us"], stamp["vm_hwm_kb"],
                stamp["vm_rss_kb"], stamp["defs"], stamp["hir"], stamp["bodies"]))
    else:
        lines.append("| phase | VmHWM (kB) | VmRSS (kB) | defs | hir | bodies |")
        lines.append("|---|---:|---:|---:|---:|---:|")
        for stamp in stamps:
            lines.append("| %s | %d | %d | %d | %d | %d |" % (
                stamp["phase"], stamp["vm_hwm_kb"], stamp["vm_rss_kb"],
                stamp["defs"], stamp["hir"], stamp["bodies"]))
    lines.append("")
    if timed:
        lines.extend(textwrap.wrap(
            "The clock columns are the driver's own readings at each boundary: `us` from the "
            "run's start, and in brackets the microseconds since the previous boundary, taken "
            "around the boundary's own readings so no phase is charged for an instrument. They "
            "charge no child process, so on a rung that links the linker's seconds are in the "
            "wall a harness measured and not here.",
            width=100))
        lines.append("")
    lines.extend(textwrap.wrap(
        "The defs, hir and bodies columns are the store rows of the program itself: the synthesised "
        "`std` prelude is spliced into the crate root before lowering and sits in the same store, so "
        "its rows are set aside rather than counted here (the artifact keeps the library's share as "
        "`prelude_rows`).",
        width=100))
    lines.append("")
    lines.extend(textwrap.wrap(
        "Peak over the run: **%d kB**; %d phases stamped once each, in the driver's order; the module "
        "was assembled by `%s` and the object linked by `%s`. The subject is `%s` at sha256 `%s`. "
        "Measured on the device `%s`, not in CI, and re-derived by `./scripts/compiler_slice.py` from "
        "`%s`. A run writes that file and `--check` re-derives every figure above from it, so no figure here is typed."
        % (peak, len(stamps), compiler["assembler"], compiler["cc"],
           subject.path, artifact["subject"]["sha256"][:16], artifact["host"], subject.artifact),
        width=100))
    return "\n".join(lines)


def page_with(page, subject, block):
    start = page.find(subject.begin)
    if start < 0:
        return None
    start += len(subject.begin)
    end = page.find(subject.end, start)
    if end < 0:
        return None
    return page[:start] + "\n\n" + block + "\n\n" + page[end:]


def check_subject(page_text, subject, artifact):
    problems = []
    # The artifact names its subject; the fixture on disk is the subject. A digest
    # nothing re-derives is a published number tied to nothing, so a fake one would
    # pass every other rule in this file.
    fixture = os.path.join(ROOT, subject.path)
    try:
        with open(fixture, "rb") as f:
            bytes_on_disk = f.read()
    except OSError as e:
        raise NoSubject("%s: %s" % (subject.path, e))
    digest = hashlib.sha256(bytes_on_disk).hexdigest()
    if artifact["subject"].get("sha256") != digest:
        problems.append("%s: the artifact's subject sha256 is %r and the fixture on disk is %s"
                        % (subject.name, artifact["subject"].get("sha256"), digest))
    if artifact["subject"].get("source") != bytes_on_disk.decode("utf-8", "replace"):
        problems.append("%s: the artifact's subject source is not the fixture's bytes" % subject.name)
    if not (artifact["program"].get("stdout") or "").strip():
        problems.append("%s: the artifact records no program output" % subject.name)
    order = [stamp["phase"] for stamp in artifact["stamps"]]
    if order != PHASES:
        problems.append("%s: the artifact's phases are not the driver's documented order: %s"
                        % (subject.name, order))
    empty = [stamp["phase"] for stamp in artifact["stamps"] if not stamp.get("vm_hwm_kb")]
    if empty:
        problems.append("%s: these phases stamped no peak resident set: %s" % (subject.name, empty))
    # `vm_rss_kb` is its own reading and its own published number; a zero there is
    # an unstamped phase, not a phase that used no memory.
    unread = [stamp["phase"] for stamp in artifact["stamps"] if not stamp.get("vm_rss_kb")]
    if unread:
        problems.append("%s: these phases stamped no resident set: %s" % (subject.name, unread))
    # The store's own shape across the run: lowering is where it fills, and nothing
    # after it adds a HIR row. A row that moves is a row someone wrote by hand.
    # Every block is checked, so a second subject cannot escape this rule.
    lowered = artifact["stamps"][PHASES.index("lower")]
    if not (lowered.get("defs", 0) >= 1 and lowered.get("hir", 0) >= 1 and lowered.get("bodies", 0) >= 1):
        problems.append("%s: the lower boundary lowered nothing: %r" % (subject.name, lowered))
    for stamp in artifact["stamps"][PHASES.index("lower"):]:
        if stamp.get("hir") != lowered.get("hir"):
            problems.append("%s: %s holds %s HIR rows and lowering left %r"
                            % (subject.name, stamp["phase"], stamp.get("hir"), lowered.get("hir")))
    for stamp in artifact["stamps"][:PHASES.index("lower")]:
        if stamp.get("defs", 0) or stamp.get("hir", 0):
            problems.append("%s: %s already holds store rows, so the boundary is not a boundary"
                            % (subject.name, stamp["phase"]))
    block = render(subject, artifact)
    expected = page_with(page_text, subject, block)
    if expected is None:
        raise NoSubject("README.md has no %s block: `%s` and `%s` have to bracket it"
                        % (subject.name, subject.begin, subject.end))
    if expected == page_text:
        return problems
    diff = list(difflib.unified_diff(page_text.splitlines(), expected.splitlines(),
                                     "README.md", "rendered from the artifact", lineterm=""))
    problems.append("%s: the README's block does not re-derive from %s" % (subject.name, subject.artifact))
    return problems + diff[:40]


def check(page_text, artifacts):
    problems = []
    for subject in SUBJECTS:
        problems.extend(check_subject(page_text, subject, artifacts[subject.name]))
    return problems


def mutations(page_text):
    """Every integer the blocks publish, one at a time, moved by one."""
    out = []
    for subject in SUBJECTS:
        start = page_text.find(subject.begin)
        end = page_text.find(subject.end, start)
        if start < 0 or end < 0:
            raise NoSubject("README.md has no %s block to mutate" % subject.name)
        block_start, block_end = start + len(subject.begin), end
        block = page_text[block_start:block_end]
        for match in re.finditer(r"(?<![\w.])\d+(?![\w.])", block):
            moved = str(int(match.group(0)) + 1)
            mutated = page_text[:block_start] + block[:match.start()] + moved + block[match.end():] + page_text[block_end:]
            out.append((match.group(0), moved, mutated))
    return out


def measure(subject):
    """Build the driver, build one fixture through cargo, run it, read the stamps."""
    # Every time, not only when the binary is absent: `compiler/target` can be
    # restored from a cache an earlier run saved, and a binary that exists is not
    # a binary of this tree. `cargo build` is incremental, so an up-to-date tree
    # costs a second and a stale one is rebuilt instead of stamped.
    #
    # From `compiler/` rather than `--manifest-path` from the root: cargo reads
    # the `.cargo/config.toml` beside the directory it runs in and rustup reads
    # `rust-toolchain.toml` from the working directory upward, so a build started
    # at the root picks up neither and compiles the proc-macro host against stable
    # (E0554). This hid behind a `compiler/target` that an earlier step in the
    # same job had already filled with the pinned toolchain; a job that builds the
    # slice on its own found it immediately.
    build = subprocess.run(["cargo", "build", "-p", "busty-driver"],
                           cwd=os.path.join(ROOT, "compiler"),
                           capture_output=True, text=True)
    if build.returncode != 0:
        raise SystemExit("could not build bustc:\n%s\n%s" % (build.stdout, build.stderr))
    if not os.path.exists(BUSTC):
        raise NoSubject("no driver binary at compiler/target/debug/bustc after a build")

    work = tempfile.mkdtemp(prefix="busty-slice-")
    stamps_path = os.path.join(work, "stamps.json")
    env = dict(os.environ)
    env.update({
        "RUSTC": BUSTC,
        "CARGO_TARGET_DIR": os.path.join(work, "target"),
        "BUSTY_PHASE_STAMPS": stamps_path,
    })
    for unset in ("RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTC_BOOTSTRAP"):
        env.pop(unset, None)
    started = time.time()
    build = subprocess.run(["cargo", "build", "--offline"], cwd=subject.fixture_dir, env=env,
                           capture_output=True, text=True)
    elapsed = time.time() - started
    if build.returncode != 0:
        raise NoSubject("cargo build of %s failed with RUSTC=%s:\n%s\n%s"
                        % (subject.name, BUSTC, build.stdout, build.stderr))
    binary = os.path.join(env["CARGO_TARGET_DIR"], "debug", subject.crate)
    if not os.path.exists(binary):
        raise NoSubject("cargo reported success and wrote no binary at %s" % binary)
    ran = subprocess.run([binary], capture_output=True, text=True)
    if ran.returncode != 0 or not ran.stdout.strip():
        raise NoSubject("%s printed %r and exited %d; a measured program prints and exits 0"
                        % (subject.name, ran.stdout, ran.returncode))

    try:
        with open(stamps_path) as f:
            stamps = json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("the build wrote no stamps at %s: %s" % (stamps_path, e))
    # `--measure` is the CI step: a green measurement over an empty instrument is
    # the failure this repository's rules name first, so it is refused here too.
    require_stamps(stamps.get("stamps"), stamps_path)

    source_path = os.path.join(ROOT, subject.path)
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

    probe = subprocess.run([BUSTC, "-vV"], capture_output=True, text=True).stdout.splitlines()
    llvm = next((line for line in probe if line.startswith("LLVM version:")), "LLVM version: absent")

    artifact = {
        "subject": {
            "crate": subject.crate,
            "path": subject.path,
            "source": source_bytes.decode("utf-8", "replace"),
            "sha256": hashlib.sha256(source_bytes).hexdigest(),
        },
        "interface": "cargo build with RUSTC naming bustc",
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
                 "small crate: these are process-floor readings, not a budget claim.",
        "stamps": stamps.get("stamps", []),
        # The store rows the columns leave out. Not rendered: every figure in the
        # block is one `--check` re-derives, and a number no check reads is a claim
        # with nothing behind it.
        "prelude_rows": stamps.get("prelude_rows"),
    }
    shutil.rmtree(work, ignore_errors=True)
    return artifact


def report(ok, problems, artifacts=None, mutations_caught=None, text=False):
    out = {"ok": ok, "problems": problems}
    if artifacts is not None:
        out["artifacts"] = {subject.name: subject.artifact for subject in SUBJECTS if subject.name in artifacts}
        out["peaks"] = {name: max(stamp["vm_hwm_kb"] for stamp in artifact["stamps"])
                        for name, artifact in artifacts.items()}
    if mutations_caught is not None:
        out["mutations_caught"] = mutations_caught
    if text:
        print(("ok" if ok else "FAILED") + (" — " + "; ".join(problems[:3]) if problems else ""))
        if mutations_caught is not None:
            print("%d mutations, %d caught" % mutations_caught)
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


def artifact_override(value):
    """`--artifact PATH` (the `hello` subject) or `--artifact name=PATH`."""
    if "=" in value:
        name, path = value.split("=", 1)
        if name not in BY_NAME:
            raise NoSubject("--artifact names an unknown subject `%s`" % name)
        return BY_NAME[name], path
    return BY_NAME["hello"], value


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", action="store_true", help="measure, write the artifacts and render the page")
    ap.add_argument("--check", action="store_true", help="check the committed page against the artifacts (default)")
    ap.add_argument("--mutate", action="store_true", help="check, then require every published number to be gated")
    ap.add_argument("--measure", action="store_true", help="measure only; one JSON object on stdout")
    ap.add_argument("--subject", choices=sorted(BY_NAME), help="measure or write only this subject")
    ap.add_argument("--out", help="with --measure, write the measured artifact here instead of stdout")
    ap.add_argument("--artifact", action="append", default=[],
                    help="override one artifact: PATH (the hello subject) or name=PATH; repeatable")
    ap.add_argument("--page", default=PAGE)
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    ap.add_argument("--json", action="store_true", help="one JSON object on stdout; the default")
    args = ap.parse_args(argv)

    try:
        if args.measure:
            selected = [BY_NAME[args.subject]] if args.subject else SUBJECTS
            if len(selected) != 1:
                measured = {subject.name: measure(subject) for subject in selected}
                text = json.dumps(measured, indent=2)
                if args.out:
                    # The CI step uploads this file: every measured subject's
                    # artifact has to land in it, not only the last one printed.
                    with open(args.out, "w") as f:
                        f.write(text + "\n")
                else:
                    print(text)
                return 0
            artifact = measure(selected[0])
            if args.out:
                with open(args.out, "w") as f:
                    json.dump(artifact, f, indent=2)
                    f.write("\n")
            else:
                print(json.dumps(artifact, indent=2))
            return 0
        if args.write:
            artifacts = {}
            with open(args.page) as f:
                page = f.read()
            selected = [BY_NAME[args.subject]] if args.subject else SUBJECTS
            for subject in selected:
                artifact = measure(subject)
                os.makedirs(os.path.dirname(subject.artifact_path), exist_ok=True)
                with open(subject.artifact_path, "w") as f:
                    json.dump(artifact, f, indent=2)
                    f.write("\n")
                artifacts[subject.name] = artifact
                rendered = page_with(page, subject, render(subject, artifact))
                if rendered is None:
                    return report(False, ["README.md has no %s block to write into" % subject.name], text=args.text)
                page = rendered
            with open(args.page, "w") as f:
                f.write(page)
            return report(True, [], artifacts, text=args.text)

        overrides = {}
        for value in args.artifact:
            subject, path = artifact_override(value)
            overrides[subject.name] = path
        artifacts = {subject.name: load_artifact(subject, overrides.get(subject.name)) for subject in SUBJECTS}
        with open(args.page) as f:
            page = f.read()
        problems = check(page, artifacts)
        if problems:
            return report(False, problems, artifacts, text=args.text)
        if args.mutate:
            tried = 0
            caught = 0
            escaped = []
            for old, new, mutated_page in mutations(page):
                tried += 1
                if check(mutated_page, artifacts):
                    caught += 1
                else:
                    escaped.append("%s -> %s" % (old, new))
            if escaped:
                return report(False, ["a mutation of a block passed the check: %s" % ", ".join(escaped[:10])],
                              artifacts, (tried, caught), text=args.text)
            if tried == 0:
                return report(False, ["the blocks publish no number, so the check proves nothing"], artifacts,
                              (0, 0), text=args.text)
            return report(True, [], artifacts, (tried, caught), text=args.text)
        return report(True, [], artifacts, text=args.text)
    except NoSubject as e:
        return missing([str(e)], args.text)
    except (KeyError, TypeError, ValueError) as e:
        # A truncated or hand-written artifact used to leave a traceback and exit 1;
        # a check that cannot read its subject is the documented 4, not a crash.
        return missing(["%s is not a readable artifact: %r" % (args.artifact or "the artifact", e)], args.text)


if __name__ == "__main__":
    sys.exit(main())
