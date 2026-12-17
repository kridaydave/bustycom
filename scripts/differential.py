#!/usr/bin/env python3
"""Ordinary code, both compilers, and only what they disagree about.

The conformance gate measures the corpus: `failed` counts rows the corpus names,
so a wrong answer on a shape nobody wrote a row for is a *missing* row, not a
failing one. Two of 16 Dec's worst defects lived through `ok: true, failed: 0`
-- `"abc".chars().collect::<String>()` building a `Vec<char>`, and
`impl Num for S` accepted for a non-`Copy` `S`. Every one of that day's wrong
answers was found the same way: a person wrote five lines, compiled them with
both compilers, and diffed.

This is that loop, standing. It walks a directory of small programs -- or one
level of group directories inside it, one group per area a user works in --
compiles each with a release `bustc` and with `rustc`, runs both, and reports
only the differences. **It has no golden files and no expected output: `rustc` is the
oracle, and that is the point.** Its product is a list of divergences to look
at, never a pass/fail gate -- it is not wired into `selftest`, `gate_lanes.sh`
or any workflow, and it must not be. A probe that can be answered by deleting a
program is a gate, and this one exists precisely because a gate cannot see what
the corpus does not name.

Four comparisons, each of which cost a defect:

  stdout   the bytes each program prints. `collect::<String>()` printing
           `['a','b','c']` is this rule and nothing else.
  exit     the status, not only the text. A program that segfaults after
           printing the right first line is a defect, and three of the day's
           (#1134's trim, #1146's assignment, #1138's double free) were exactly
           that shape.
  stderr   the first line of the run's own stderr, so a panic on the way out is
           compared as well as the output it printed first.
  memory   under `valgrind --leak-check=full` when the corpus is run with it:
           allocated blocks against freed ones, and valgrind's error summary. A
           double free printed correct text before aborting (#1138); text alone
           would have called it a pass.

The command line of each arm is as close to the same as the two compilers allow:
`bustc --edition 2021 prog.rs -o prog` and
`rustc --edition 2021 -C overflow-checks=off prog.rs -o prog`. The edition is named on
both arms because the two compilers do not default to the same one -- `rustc` 1.99 is
2015 and this build is 2021 -- and a program whose meaning turns on the edition
(`array.into_iter()`, for one) otherwise reads as a divergence of the program rather
than as a difference between two languages. Both
link through the system `cc` in process (`bustc` itself, never a hand `cc` of
the object alone -- that object has no `main`, and a hand link reports
`undefined reference` that reads as a codegen bug). `overflow-checks=off` is
what makes the arms agree on the one thing this build documents: it wraps on
overflow and says so at compile time. Without it, every overflowing program
would diverge on the known gap and hide the unknown ones.

Every program is copied into a scratch directory before it is compiled. A per-item
object now goes to a private directory under the temp directory, but a `bustc` old
enough to write `busty_out.objN/` beside its input leaves an artefact gitignored into
invisibility, and that makes the next `conformance.py --gate` fail the whole run with
`cannot be read as UTF-8 source`. The run asserts afterwards that the corpus
directory gained no such directory.

    ./scripts/differential.py --text
    ./scripts/differential.py --bustc compiler/target/release/bustc --text
    ./scripts/differential.py --filter string --text
    ./scripts/differential.py --valgrind none          # a host without valgrind

Exit 0 when every program agreed, 3 when at least one diverged (a difference to
read, not a verdict on the compiler), 2 on bad input.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# The one edition both arms are compiled at. It is written down rather than left
# to each compiler's default because those defaults differ: `rustc` 1.99 is 2015
# and this build is 2021, and an unstated edition makes an edition-sensitive
# program read as a divergence of the program instead of a difference between two
# languages. 2021 is what a `bustc` user gets when they pass nothing.
EDITION = "2021"
RELEASE_BUSTC = os.path.join(ROOT, "compiler", "target", "release", "bustc")
PROBE = os.path.join(ROOT, "compiler", "probe")

KINDS = ("build", "corpus", "stdout", "stderr", "exit", "memory")

# What a divergence keeps of an arm's output. The whole thing goes to the
# artifact under `--keep`; the report carries enough to recognise the shape.
CAPTURE = 2000


def fail(message, code=2):
    sys.stderr.write(json.dumps({"error": message}) + "\n")
    sys.exit(code)


def md5(path):
    with open(path, "rb") as handle:
        return hashlib.md5(handle.read()).hexdigest()


def text(payload, cap=CAPTURE):
    """The bytes as a reader can compare them, with a truncation marker."""
    if payload is None:
        return None
    shown = payload[:cap].decode("utf-8", "backslashreplace")
    return shown if len(payload) <= cap else shown + "…(%d bytes)" % len(payload)


# `thread 'main' (4055) panicked at …`: the id is the thread's, and the main
# thread's is the process's, so two runs never print the same bytes.
THREAD_ID = re.compile(r"^(thread '[^']*') \(\d+\)( panicked at )")


def first_line(payload):
    """The first line that says something, because a panic's first line is empty.

    A Rust panic writes `\nthread 'main' (<tid>) panicked at …`, so the literally
    first line of a program that printed correct output and then aborted is the
    empty string -- which agrees with a program that did not panic at all. Skipping
    blank lines is what makes this rule see #1138's shape, and the thread id is
    masked because a frame's place is what a reader compares, not the run's id.
    """
    for line in (payload or b"").split(b"\n"):
        if line.strip():
            return THREAD_ID.sub(r"\1 (<tid>)\2", text(line, 400))
    return ""


def first_error(payload):
    """What a compiler said about the program, not what it warned about the build.

    Every `bustc` compile opens with the overflow warning, so the first line of
    stderr names the toolchain rather than the defect. The first line that starts
    `error` is the one a reader can act on; a compiler that said nothing at all
    falls back to its first line.
    """
    for line in (payload or b"").split(b"\n"):
        if line.startswith(b"error"):
            return text(line, 400)
    return first_line(payload)


def status_of(code):
    """`exit` as a program's status: a number, or the signal that ended it."""
    if code is not None and code < 0:
        return {"signal": -code}
    return {"exit": code}


# --- the two compilers -------------------------------------------------------


def provenance(path, extra=()):
    """Which binary this is, in the terms a report has to be quotable in."""
    argv = [path, *extra]
    try:
        version = subprocess.run(
            argv, capture_output=True, timeout=120, check=False
        )
        version_text = first_line(version.stdout) or first_line(version.stderr)
        if version.returncode != 0:
            version_text = None
    except (OSError, subprocess.TimeoutExpired):
        fail("%s does not answer %s" % (path, " ".join(extra)))
    return {
        "path": path,
        "md5": md5(path),
        "mtime": os.path.getmtime(path),
        "version": version_text,
    }


def bustc_provenance(path):
    out = provenance(path, ("--version",))
    try:
        backend = subprocess.run(
            [path, "--print", "busty-backend"], capture_output=True, timeout=120, check=False
        )
        out["backend"] = first_line(backend.stdout) or None
    except (OSError, subprocess.TimeoutExpired):
        out["backend"] = None
    return out


# --- one arm -----------------------------------------------------------------


def compile_arm(compiler, argv, source, binary, timeout):
    """Compile `source` to `binary` with one compiler; a refusal is data."""
    try:
        started = subprocess.run(
            [compiler, *argv, source, "-o", binary],
            capture_output=True,
            timeout=timeout,
            cwd=os.path.dirname(source),
            check=False,
        )
    except subprocess.TimeoutExpired:
        return {"ok": False, "timed_out": True, "status": {"timeout": timeout},
                "stderr_first": None, "stderr": None}
    produced = os.path.isfile(binary)
    return {
        "ok": started.returncode == 0 and produced,
        "status": status_of(started.returncode),
        "timed_out": False,
        "stderr_first": first_error(started.stderr),
        "stderr": text(started.stderr),
        "binary": produced,
        "exit_status": started.returncode,
    }


def run_arm(binary, timeout):
    """Run one binary: its stdout bytes, its exit status, its first stderr line."""
    try:
        ran = subprocess.run(
            [binary], capture_output=True, timeout=timeout, check=False,
            cwd=os.path.dirname(binary),
        )
    except subprocess.TimeoutExpired:
        return {"status": {"timeout": timeout}, "stdout": None, "stderr_first": None}
    except OSError as why:
        return {"status": {"unrunnable": str(why)}, "stdout": None, "stderr_first": None}
    return {
        "status": status_of(ran.returncode),
        "stdout": ran.stdout,
        "stderr_first": first_line(ran.stderr),
    }


ALLOCS = re.compile(r"total heap usage: ([\d,]+) allocs, ([\d,]+) frees")
ERRORS = re.compile(r"ERROR SUMMARY: ([\d,]+) errors")
IN_USE = re.compile(r"in use at exit: ([\d,]+) bytes in ([\d,]+) blocks")
LOST = re.compile(r"definitely lost: ([\d,]+) bytes in ([\d,]+) blocks")


def valgrind_arm(binary, log, timeout):
    """The same binary under `--leak-check=full`: blocks in against blocks out."""
    try:
        ran = subprocess.run(
            [
                "valgrind", "--leak-check=full", "--error-exitcode=101",
                "--log-file=" + log, binary,
            ],
            capture_output=True,
            timeout=timeout,
            check=False,
            cwd=os.path.dirname(binary),
        )
    except (subprocess.TimeoutExpired, OSError):
        return {"ran": False}
    try:
        with open(log, errors="replace") as handle:
            report = handle.read()
    except OSError:
        return {"ran": False}
    allocs, frees, errors, in_use, lost = None, None, None, None, None
    found = ALLOCS.search(report)
    if found:
        allocs = int(found.group(1).replace(",", ""))
        frees = int(found.group(2).replace(",", ""))
    found = ERRORS.search(report)
    if found:
        errors = int(found.group(1).replace(",", ""))
    found = IN_USE.search(report)
    if found:
        in_use = int(found.group(2).replace(",", ""))
    found = LOST.search(report)
    if found:
        lost = int(found.group(2).replace(",", ""))
    return {
        "ran": True,
        "allocs": allocs,
        "frees": frees,
        "errors": errors,
        "in_use_blocks": in_use,
        "lost_blocks": lost,
        "status": status_of(ran.returncode),
    }


# --- the corpus --------------------------------------------------------------


def programs(corpus):
    """Every program in the corpus, by name.

    Three shapes, one level of either kind: a `.rs` file at the root, a directory
    with `main.rs` (one program of several files), or a directory of `.rs` files --
    a *group*, named for the area a user is in when they hit the shape
    (`collections`, `patterns`, ...). A group's programs are named
    `<group>/<file>` so a `--filter` and a report row both say which surface the
    program covers.
    """
    if not os.path.isdir(corpus):
        fail("%s is not a directory" % corpus)
    found = []
    for name in sorted(os.listdir(corpus)):
        path = os.path.join(corpus, name)
        if name.endswith(".rs") and os.path.isfile(path):
            found.append((name[:-3], path, None))
        elif os.path.isdir(path) and os.path.isfile(os.path.join(path, "main.rs")):
            found.append((name, os.path.join(path, "main.rs"), path))
        elif os.path.isdir(path):
            for inner in sorted(os.listdir(path)):
                if inner.endswith(".rs") and os.path.isfile(os.path.join(path, inner)):
                    found.append((os.path.join(name, inner[:-3]),
                                  os.path.join(path, inner), None))
    if not found:
        fail("%s holds no programs (`*.rs`, a directory with `main.rs`, or a "
             "directory of `*.rs` files)" % corpus)
    return found


ARTIFACT = re.compile(r"busty_out\.obj|\.o$")


def stray_artifacts(corpus):
    """What a compile beside a corpus case leaves, which is what must not appear.

    Checked two levels down, because a group is a directory the compiler is one
    `cd` away from.
    """
    found = []
    for name in sorted(os.listdir(corpus)):
        path = os.path.join(corpus, name)
        if ARTIFACT.search(name):
            found.append(name)
        elif os.path.isdir(path):
            found.extend(os.path.join(name, inner) for inner in sorted(os.listdir(path))
                         if ARTIFACT.search(inner))
    return found


# --- the comparison ----------------------------------------------------------


def divergence(name, kind, arms, note=None):
    row = {"program": name, "kind": kind}
    if note:
        row["note"] = note
    row.update(arms)
    return row


def compare(name, ours, theirs, memory, valgrind):
    """Everything the two arms disagree about for one program, or nothing."""
    found = []

    if not ours["ok"] and theirs["ok"]:
        found.append(divergence(
            name, "build",
            {"bustc": {"timed_out": ours.get("timed_out", False),
                       "refused": ours["stderr_first"], "status": ours["status"]},
             "rustc": {"compiled": True}},
            note="bustc did not compile a program rustc compiles",
        ))
        return found
    if ours["ok"] and not theirs["ok"]:
        found.append(divergence(
            name, "corpus",
            {"bustc": {"compiled": True},
             "rustc": {"timed_out": theirs.get("timed_out", False),
                       "refused": theirs["stderr_first"], "status": theirs["status"]}},
            note="rustc refuses this program, so it is not a seed: fix the corpus case",
        ))
        return found
    if not ours["ok"] and not theirs["ok"]:
        found.append(divergence(
            name, "corpus",
            {"bustc": {"refused": ours["stderr_first"]},
             "rustc": {"refused": theirs["stderr_first"]}},
            note="neither compiler accepts this program, so it compares nothing",
        ))
        return found

    if ours["status"] != theirs["status"]:
        found.append(divergence(
            name, "exit",
            {"bustc": ours["status"], "rustc": theirs["status"]},
        ))
    if ours["stdout"] != theirs["stdout"]:
        found.append(divergence(
            name, "stdout",
            {"bustc": text(ours["stdout"]), "rustc": text(theirs["stdout"])},
        ))
    if ours["stderr_first"] != theirs["stderr_first"]:
        found.append(divergence(
            name, "stderr",
            {"bustc": ours["stderr_first"], "rustc": theirs["stderr_first"]},
        ))

    if valgrind == "all":
        found.extend(memory_divergences(name, memory["bustc"], memory["rustc"]))
    return found


def memory_divergences(name, ours, theirs):
    """Memory errors the arms do not share.

    Two readings, both of which a double free leaves behind. `definitely lost`
    blocks is what the program allocated and can no longer reach, so a program
    that leaks on purpose leaks the same way under both compilers and compares
    equal. `ERROR SUMMARY` is valgrind's invalid read, write and free count -- the
    line #1138 would have written after printing the right text and aborting.

    Neither arm's *total* allocation count is compared across the compilers:
    rustc's own std keeps two blocks reachable at exit for its stdout buffer
    (measured: `in use at exit: 548 bytes in 2 blocks`, all `still reachable`),
    so a count taken across the arms reports the runtime's bookkeeping on every
    program and says nothing about the program.
    """
    if not ours.get("ran") or not theirs.get("ran"):
        return []
    found = []

    def worse(ours_side, theirs_side):
        return ours_side is not None and theirs_side is not None and ours_side > theirs_side

    if worse(ours.get("lost_blocks"), theirs.get("lost_blocks")):
        found.append(divergence(
            name, "memory",
            {"bustc": {"definitely_lost_blocks": ours["lost_blocks"],
                       "allocs": ours["allocs"], "frees": ours["frees"]},
             "rustc": {"definitely_lost_blocks": theirs["lost_blocks"],
                       "allocs": theirs["allocs"], "frees": theirs["frees"]}},
            note="blocks this program can no longer reach, on the bustc side only",
        ))
    if worse(ours.get("errors"), theirs.get("errors")):
        found.append(divergence(
            name, "memory",
            {"bustc": {"valgrind_errors": ours["errors"]},
             "rustc": {"valgrind_errors": theirs["errors"]}},
            note="valgrind found an invalid read, write or free on the bustc side only",
        ))
    return found


# --- the run -----------------------------------------------------------------


def stage(work, name, source, directory):
    """One program in its own scratch tree, never beside the corpus it came from."""
    arm_dir = os.path.join(work, name)
    os.makedirs(arm_dir, exist_ok=True)
    if directory:
        target = os.path.join(arm_dir, os.path.basename(directory))
        shutil.copytree(directory, target)
        return os.path.join(target, "main.rs"), arm_dir
    target = os.path.join(arm_dir, os.path.basename(source))
    shutil.copyfile(source, target)
    return target, arm_dir


def one(work, name, source, directory, compiler, timeout, valgrind):
    source_b, dir_b = stage(work, os.path.join("bustc", name), source, directory)
    source_r, dir_r = stage(work, os.path.join("rustc", name), source, directory)
    binary_b = os.path.join(dir_b, "probe")
    binary_r = os.path.join(dir_r, "probe")

    ours = compile_arm(
        compiler["bustc"], compiler["bustc_args"], source_b, binary_b, timeout
    )
    theirs = compile_arm(
        compiler["rustc"], compiler["rustc_args"], source_r, binary_r, timeout
    )
    if ours["ok"]:
        ours.update(run_arm(binary_b, timeout))
    if theirs["ok"]:
        theirs.update(run_arm(binary_r, timeout))

    memory = {"bustc": {"ran": False}, "rustc": {"ran": False}}
    if valgrind == "all" and ours["ok"] and theirs["ok"]:
        memory["bustc"] = valgrind_arm(
            binary_b, os.path.join(dir_b, "valgrind.log"), timeout
        )
        memory["rustc"] = valgrind_arm(
            binary_r, os.path.join(dir_r, "valgrind.log"), timeout
        )

    found = compare(name, ours, theirs, memory, valgrind)
    ran = ours["ok"] and theirs["ok"] and "status" in ours and "status" in theirs
    return found, ran, {"bustc": ours, "rustc": theirs, "memory": memory}


# --- the harness's own proof -------------------------------------------------

# Six arms, five of them the reference compiler with one defect injected. A
# harness that reports nothing is indistinguishable from one that looks at
# nothing, so the instrument has to be shown to fire, once per rule, before a
# clean run on the corpus means anything.
SELF_NULL = 'fn main() {\n    println!("{}", 1 + 1);\n}\n'

FAKE_ARM = '''#!/usr/bin/env python3
"""The reference compiler with one defect injected: %(mutation)s.

A fake arm is the only way to make a harness fire on purpose. It rewrites the
staged program and then compiles it with the real rustc, so the divergence it
produces is the defect and nothing about the machinery around it.
"""
import subprocess
import sys

args = sys.argv[1:]
src, _, out = args[-3], args[-2], args[-1]
flags = args[:-3]
body = open(src).read()
mutation = %(mutation)r
if mutation == "build":
    body = body.replace('println!("{}", 1 + 1);', 'let _: i32 = "no";')
elif mutation == "stdout":
    body = body.replace("1 + 1", "1 + 2")
elif mutation == "exit":
    body = body.replace('println!("{}", 1 + 1);',
                        'println!("{}", 1 + 1);\\n    std::process::exit(3);')
elif mutation == "stderr":
    body = body.replace('println!("{}", 1 + 1);',
                        'println!("{}", 1 + 1);\\n    assert!(false);')
elif mutation == "memory":
    body = body.replace('println!("{}", 1 + 1);',
                        'println!("{}", 1 + 1);\\n'
                        '    std::mem::forget(String::from("leak"));')
open(src, "w").write(body)
sys.exit(subprocess.run([%(reference)r, *flags, src, "-o", out]).returncode)
'''

# What each injected defect must produce. A rule that fires on the wrong kind is
# not the rule that was asked for: `assert!(false)` is a panic in the program, so
# it shows up as both a status and a line on stderr.
SELF_EXPECTED = {
    "build": ["build"],
    "stdout": ["stdout"],
    "exit": ["exit"],
    "stderr": ["exit", "stderr"],
    "memory": ["memory"],
}


def selfcheck(reference, timeout, valgrind):
    root = tempfile.mkdtemp(prefix="differential-selfcheck-")
    problems, observed = [], {}
    try:
        for mutation in ["null", *SELF_EXPECTED]:
            case = os.path.join(root, mutation, "corpus")
            os.makedirs(case)
            source = os.path.join(case, "selfcheck.rs")
            with open(source, "w") as handle:
                handle.write(SELF_NULL)
            if mutation == "null":
                # One compiler against itself: every byte must agree.
                arm = reference
            else:
                arm = os.path.join(root, mutation, "arm.py")
                with open(arm, "w") as handle:
                    handle.write(FAKE_ARM % {"mutation": mutation, "reference": reference})
                os.chmod(arm, 0o755)
            compiler = {"bustc": arm, "bustc_args": [], "rustc": reference,
                        "rustc_args": ["-C", "overflow-checks=off"]}
            found, ran, _ = one(os.path.join(root, mutation, "work"), "selfcheck",
                               source, None, compiler, timeout, valgrind)
            kinds = sorted({row["kind"] for row in found})
            observed[mutation] = kinds
            if mutation == "null":
                if found or not ran:
                    problems.append("the null arm (one compiler, both sides) diverged: %s"
                                    % kinds)
            elif valgrind == "none" and mutation == "memory":
                continue
            elif kinds != SELF_EXPECTED[mutation]:
                problems.append("injecting %s produced %s, expected %s"
                                % (mutation, kinds or "nothing", SELF_EXPECTED[mutation]))
    finally:
        shutil.rmtree(root, ignore_errors=True)
    return {"observed": observed, "problems": problems}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bustc", default=RELEASE_BUSTC,
                        help="the compiler under test (default: the release build)")
    parser.add_argument("--rustc", default="rustc", help="the reference compiler")
    parser.add_argument("--corpus", default=PROBE, help="a directory of small programs")
    parser.add_argument("--filter", default=None,
                        help="only programs whose name contains this")
    parser.add_argument("--valgrind", choices=("all", "none"), default="all",
                        help="run every compiled program under valgrind (default: all)")
    parser.add_argument("--timeout", type=int, default=60,
                        help="seconds allowed to one compile or one run")
    parser.add_argument("--keep", default=None,
                        help="keep the scratch tree here (binaries, output, valgrind logs)")
    parser.add_argument("--selfcheck", action="store_true",
                        help="prove the instrument fires: five injected defects and a null arm")
    parser.add_argument("--text", action="store_true", help="read the report instead of parsing it")
    parser.add_argument("--compact", action="store_true", help="one line of JSON")
    args = parser.parse_args()

    if not os.path.isfile(args.bustc):
        fail("%s is not a file: pass --bustc (the release build is "
             "`cd compiler && cargo build --release -p busty-driver --bin bustc`)" % args.bustc)
    reference = shutil.which(args.rustc) or args.rustc
    if not os.path.isfile(reference):
        fail("%s is not on PATH: this instrument compares against a real rustc" % args.rustc)
    args.rustc = reference
    if args.valgrind == "all" and shutil.which("valgrind") is None:
        fail("valgrind is not on PATH; pass --valgrind none and say in the report "
             "that the memory rule did not run")

    if args.selfcheck:
        checked = selfcheck(args.rustc, args.timeout, args.valgrind)
        if args.text:
            print("self-check: " + ("every rule fired" if not checked["problems"] else "BROKEN"))
            for mutation, kinds in checked["observed"].items():
                print("  %-8s -> %s" % (mutation, ", ".join(kinds) or "nothing"))
        else:
            print(json.dumps({"selfcheck": checked}, indent=2))
        for problem in checked["problems"]:
            sys.stderr.write(json.dumps({"error": problem}) + "\n")
        return 0 if not checked["problems"] else 2

    corpus = os.path.abspath(args.corpus)
    cases = [(name, source, directory) for name, source, directory in programs(corpus)
             if not args.filter or args.filter in name]
    if not cases:
        fail("no program in %s matches %r" % (corpus, args.filter))

    before = stray_artifacts(corpus)
    work = os.path.abspath(args.keep) if args.keep else tempfile.mkdtemp(prefix="differential-")
    os.makedirs(work, exist_ok=True)

    compiler = {
        "bustc": args.bustc,
        # The same work on both sides: one source, one output, one edition, and
        # the one documented gap (this build wraps where debug rustc panics)
        # turned off so that it cannot wear a divergence's shape.
        #
        # The edition has to be written down. Both compilers default to their
        # own: `rustc` 1.99 is 2015 and this build is 2021, so an unstated
        # edition compares two languages and reports the difference as a
        # divergence of the program. `array.into_iter()` is the shape that
        # teaches it: 2015 resolves it through `&[T]`, which borrows and drops
        # at the end of the block, and 2021 consumes the array, which drops
        # each binding at the end of its own turn -- so one program prints
        # `own p, drop p, own q, drop q` under one arm and `own p, own q,
        # drop p, drop q` under the other, with nothing wrong on either side.
        # 2021 is the edition written here because it is the one this build
        # defaults to, so every program's meaning is what a `bustc` user gets.
        "bustc_args": ["--edition", EDITION],
        "rustc": args.rustc,
        "rustc_args": ["--edition", EDITION, "-C", "overflow-checks=off"],
    }

    divergences, compared, observations = [], 0, {}
    for name, source, directory in cases:
        found, ran, seen = one(work, name, source, directory, compiler,
                               args.timeout, args.valgrind)
        compared += 1 if ran else 0
        observations[name] = {"kind": sorted({row["kind"] for row in found}) if found
                              else "agreed"}
        divergences.extend(found)

    after = stray_artifacts(corpus)
    if after != before:
        fail("this run left %s in %s: every case must be compiled from a copy"
             % (", ".join(sorted(set(after) - set(before))), corpus))
    if not args.keep:
        shutil.rmtree(work, ignore_errors=True)

    kinds = {}
    for row in divergences:
        kinds[row["kind"]] = kinds.get(row["kind"], 0) + 1

    report = {
        "corpus": corpus,
        "programs": len(cases),
        "compared": compared,
        "diverged": len({row["program"] for row in divergences}),
        "kinds": kinds,
        "rules": {
            "stdout": "the bytes each program prints, compared exactly",
            "exit": "the status, because a program that dies after printing is a defect",
            "stderr": "the first line of the run's own stderr",
            "memory": "allocs against frees and valgrind's error summary, per arm"
                      if args.valgrind == "all" else "did not run (--valgrind none)",
        },
        "arbiter": {"bustc": bustc_provenance(args.bustc),
                    "rustc": provenance(args.rustc, ("--version",))},
        "observations": observations,
        "divergences": divergences,
        "scratch": work if args.keep else None,
    }
    if kinds.get("corpus"):
        report["problems"] = [
            "%s: rustc refuses this program, so it is not a seed" % row["program"]
            for row in divergences if row["kind"] == "corpus"
        ]

    out = (json.dumps(report, separators=(",", ":")) if args.compact
           else json.dumps(report, indent=2))

    if args.text:
        head = "%d programs, %d ran under both, %d diverged" % (
            report["programs"], report["compared"], report["diverged"])
        print(head + " (" + (", ".join("%d %s" % (n, k) for k, n in sorted(kinds.items()))
                             or "nothing to look at") + ")")
        print("bustc %s md5 %s   rustc %s" % (
            report["arbiter"]["bustc"]["path"], report["arbiter"]["bustc"]["md5"],
            report["arbiter"]["rustc"]["version"]))
        if args.valgrind == "none":
            print("memory rule did not run")
        for row in divergences:
            detail = {k: v for k, v in row.items()
                      if k not in ("program", "kind", "bustc", "rustc")}
            print("%-28s %-7s %s" % (row["program"], row["kind"],
                                     "; ".join("%s=%r" % (k, v) for k, v in detail.items())))
            if "bustc" in row or "rustc" in row:
                print("    bustc %s" % json.dumps(row.get("bustc")))
                print("    rustc %s" % json.dumps(row.get("rustc")))
    else:
        print(out)

    return 0 if not divergences else 3


if __name__ == "__main__":
    sys.exit(main())
