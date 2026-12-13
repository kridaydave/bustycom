#!/usr/bin/env python3
"""The equivalence gate: does this compiler produce rustc's results?

Three comparisons against a named reference compiler, plus the two checks that
decide whether the harness may judge anything at all.

- **object**: compile each corpus crate with both compilers at `-Copt-level=0`
  and `-Copt-level=3`, compare the emitted object code byte for byte. A
  difference is only tolerated when `experiments/equiv/known-differences.json`
  names its cause; otherwise it is a failure.
- **diag**: compile a corpus of deliberately broken crates, one per error class,
  and compare the diagnostics after normalising paths: level, code, message and
  every span's line and *column*.
- **ui**: run a subset of rustc's own `tests/ui` tests, annotated with
  `//~ ERROR` markers, and compare the outcome per file. The subset is fetched
  from the rust repository at the reference tag (or read from a checkout).

The harness must prove it can fail before it judges anything:

- **null**: the same compiler against itself must come back identical, byte for
  byte, for every artifact — object files and stderr.
- **mutation**: one flipped constant in a corpus crate must change the object,
  and one shifted column in a broken crate must change a diagnostic's span.

    ./scripts/equiv.py --reference $(which rustc) --suite all --text
    ./scripts/equiv.py --reference rustc-1.96.1 --candidate thin=./target/release/rustc

With no `--candidate`, the candidate is the reference: every suite runs as the
harness's own smoke test, and the report says that no second compiler exists yet.
Exit 0 when the harness's self-checks pass and every suite agrees, 3 when a
comparison differs or a self-check fails, 2 on bad input.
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
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CORPUS = os.path.join(ROOT, "experiments", "equiv")
CRATES = os.path.join(CORPUS, "crates")
DIAGNOSTICS = os.path.join(CORPUS, "diagnostics")
KNOWN = os.path.join(CORPUS, "known-differences.json")
UI_CACHE = os.path.expanduser("~/.capy/work/equiv-ui")
UI_TAG = "1.96.1"
UI_INDEX = "tests/ui/typeck"

SUITES = ("object", "diag", "ui", "null", "mutate")


def fail(message, code=2):
    print(json.dumps({"error": message}))
    sys.exit(code)


def sha256(payload):
    return hashlib.sha256(payload).hexdigest()


def sha256_file(path):
    with open(path, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


# --- compilers ---------------------------------------------------------------


class Compiler:
    """One rustc, named, identified by its own version string and bytes."""

    def __init__(self, name, path):
        self.name = name
        self.path = path
        done = subprocess.run([path, "-vV"], capture_output=True, text=True, timeout=120)
        if done.returncode != 0:
            fail(f"{path} does not answer -vV: {done.stderr.strip()[:300]}")
        self.version = done.stdout.strip()
        self.first_line = self.version.splitlines()[0] if self.version else ""
        self.sha = sha256_file(path)

    def identity(self):
        return {"name": self.name, "path": self.path, "version": self.first_line,
                "sha256": self.sha}


def parse_compiler(spec, default_name):
    if "=" in spec and not os.path.exists(spec):
        name, path = spec.split("=", 1)
    else:
        name, path = default_name, spec
    resolved = shutil.which(path) or (path if os.path.exists(path) else None)
    if not resolved:
        fail(f"no rustc at {path}")
    return Compiler(name, resolved)


# --- object code -------------------------------------------------------------


def compile_object(compiler, source, opt, outdir, tag):
    obj = os.path.join(outdir, f"{tag}-o{opt}.o")
    done = subprocess.run(
        [compiler.path, "--crate-type=lib", "--edition", "2021",
         "--emit=obj", f"-Copt-level={opt}", "-Ccodegen-units=1",
         "-Cmetadata=equiv", "-Cdebuginfo=0", "--cap-lints=allow",
         "-o", obj, source],
        capture_output=True, text=True, timeout=300,
    )
    if done.returncode != 0 or not os.path.exists(obj):
        return {"ok": False, "stderr": done.stderr[-1500:]}
    with open(obj, "rb") as handle:
        payload = handle.read()
    return {"ok": True, "sha256": sha256(payload), "bytes": len(payload), "path": obj}


def compile_ir(compiler, source, opt, outdir, tag):
    ir = os.path.join(outdir, f"{tag}-o{opt}.ll")
    done = subprocess.run(
        [compiler.path, "--crate-type=lib", "--edition", "2021",
         "--emit=llvm-ir", f"-Copt-level={opt}", "-Ccodegen-units=1",
         "-Cmetadata=equiv", "--cap-lints=allow", "-o", ir, source],
        capture_output=True, text=True, timeout=300,
    )
    if done.returncode != 0 or not os.path.exists(ir):
        return None
    with open(ir, "r", errors="replace") as handle:
        return handle.read()


def refusal_reason(done):
    """The first error line a compiler printed, for a case that has no object."""
    lines = [line.strip() for line in (done.get("stderr") or "").splitlines() if line.strip()]
    errors = [line for line in lines if line.startswith("error")]
    return (errors or lines or ["the compiler printed nothing"])[0][:300]


def object_suite(reference, candidate, outdir, cases=None):
    """Byte-identical object code over the corpus at two optimisation levels.

    A row has one of three verdicts. `identical` and `differing` are comparisons,
    which need an object from both compilers. A case where either side produced
    no object is `unavailable`: a refusal is a wall or a broken fixture, never a
    codegen difference, so it is not counted as one and it is not counted as a
    match. The suite passes only when every case was compared and every
    comparison held, so a case the candidate refuses fails the gate by name.
    """
    known = load_known_differences()
    crates = sorted(name for name in os.listdir(CRATES) if name.endswith(".rs"))
    cases = cases if cases is not None else [(crate, opt) for crate in crates for opt in (0, 3)]
    rows = []
    for crate, opt in cases:
        source = os.path.join(CRATES, crate)
        left = compile_object(reference, source, opt, outdir, f"{crate}-ref")
        right = compile_object(candidate, source, opt, outdir, f"{crate}-{candidate.name}")
        row = {"case": f"{crate}@o{opt}", "crate": crate, "opt": opt,
               "reference": left.get("sha256"), "candidate": right.get("sha256"),
               "reference_bytes": left.get("bytes"), "candidate_bytes": right.get("bytes")}
        row["cause"] = known.get(f"{crate}@o{opt}")
        silent = [side for side, done in (("reference", left), ("candidate", right))
                  if not done["ok"]]
        if silent:
            row["verdict"] = "unavailable"
            row["identical"] = False
            row["cause"] = None
            row["unavailable_sides"] = silent
            row["diagnosis"] = "; ".join(
                f"{side} produced no object: "
                + refusal_reason(left if side == "reference" else right)
                for side in silent)
        else:
            row["verdict"] = "identical" if left["sha256"] == right["sha256"] else "differing"
            row["identical"] = row["verdict"] == "identical"
            if not row["identical"]:
                row["first_difference"] = first_difference(left["path"], right["path"])
                row["ir_identical"], row["diagnosis"] = explain_ir(
                    reference, candidate, source, opt, outdir)
        rows.append(row)
    available = [row for row in rows if row["verdict"] != "unavailable"]
    unavailable = [row for row in rows if row["verdict"] == "unavailable"]
    differing = [row for row in available if not row["identical"]]
    # An explained difference is one a person signed off in
    # `known-differences.json`. The harness's own diagnosis says *what* differs
    # — the same IR modulo naming, say — and never decides that it is fine.
    unexplained = [row for row in differing if not row.get("cause")]
    reasons = []
    if not rows:
        reasons.append("the corpus produced no case")
    elif not available:
        reasons.append(f"every case was unavailable ({len(unavailable)} of {len(rows)})")
    elif unavailable:
        reasons.append(f"{len(unavailable)} unavailable case(s): "
                       + ", ".join(row["case"] for row in unavailable))
    if unexplained:
        reasons.append(f"{len(unexplained)} differing case(s)")
    return {
        "suite": "object",
        "cases": len(rows),
        "available": len(available),
        "identical": len(available) - len(differing),
        "differing": len(differing),
        "unexplained": len(unexplained),
        "unavailable": len(unavailable),
        "unavailable_cases": [row["case"] for row in unavailable],
        "rows": rows,
        "ok": not reasons,
        "reason": "; ".join(reasons),
    }


def first_difference(left, right):
    with open(left, "rb") as a, open(right, "rb") as b:
        left_bytes, right_bytes = a.read(), b.read()
    for index, (x, y) in enumerate(zip(left_bytes, right_bytes)):
        if x != y:
            return {"offset": index, "reference": x, "candidate": y}
    return {"offset": min(len(left_bytes), len(right_bytes)), "note": "one file is a prefix"}


def explain_ir(reference, candidate, source, opt, outdir):
    """What differs, in words, so a person can decide whether to sign it off.

    The comparison is alpha-equivalence over the emitted IR: function symbol
    names and SSA value names are renamed to their first-appearance index, and
    metadata attachments and attribute-group ids are dropped. Identical
    fingerprints mean the instruction stream is the same and the object
    difference is naming, attributes or metadata; a different fingerprint means
    the machine code really differs, and the first differing block is named.
    """
    left = compile_ir(reference, source, opt, outdir, "ir-ref")
    right = compile_ir(candidate, source, opt, outdir, "ir-cand")
    if left is None or right is None:
        silent = [compiler.name for compiler, ir in ((reference, left), (candidate, right))
                  if ir is None]
        return False, ("could not emit LLVM IR from " + " and ".join(silent)
                       + ": the object difference is not explained")
    left_blocks = ir_fingerprint(left)
    right_blocks = ir_fingerprint(right)
    if left_blocks == right_blocks:
        return True, ("object differs but the emitted IR is identical up to symbol and SSA "
                      "naming: the difference is names, attributes or metadata")
    for index in range(max(len(left_blocks), len(right_blocks))):
        left_block = left_blocks[index] if index < len(left_blocks) else None
        right_block = right_blocks[index] if index < len(right_blocks) else None
        if left_block != right_block:
            return False, (f"IR differs in function {index} of {len(left_blocks)}/"
                           f"{len(right_blocks)}: "
                           + first_line_difference(left_block, right_block))
    return False, "IR differs"


def first_line_difference(left, right):
    if left is None:
        return f"the reference has no function here; candidate starts with {right[:1]}"
    if right is None:
        return f"the candidate has no function here; reference starts with {left[:1]}"
    for index in range(max(len(left), len(right))):
        want = left[index] if index < len(left) else None
        got = right[index] if index < len(right) else None
        if want != got:
            return f"line {index}: reference={want!r} candidate={got!r}"
    return "no line differs"


def ir_fingerprint(text):
    """Blocks of instruction lines with names canonicalised by first appearance."""
    blocks = []
    current = None
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("define "):
            current = []
            continue
        if current is not None and line == "}":
            blocks.append(_canonical(current))
            current = None
            continue
        if current is None or not line or line.startswith(";"):
            continue
        line = re.sub(r",?\s*!\w+\s*![0-9]+", "", line)
        line = re.sub(r"\s*#[0-9]+", "", line)
        line = re.sub(r"@[\w.$]+", "@fn", line)
        current.append(line)
    return blocks


def _canonical(lines):
    names = {}
    out = []

    def rename(match):
        name = match.group(0)
        if name not in names:
            names[name] = f"%{len(names)}"
        return names[name]

    for line in lines:
        out.append(re.sub(r"%[\w.$]+", rename, line))
    return out


def load_known_differences():
    try:
        with open(KNOWN) as handle:
            return json.load(handle).get("differences", {})
    except (OSError, json.JSONDecodeError):
        return {}


# --- diagnostics -------------------------------------------------------------

SUMMARY = re.compile(r"^(?:aborting due to|\d+ warnings? emitted|\d+ errors? emitted)")


def run_diagnostics(compiler, source):
    done = subprocess.run(
        [compiler.path, "--crate-type=lib", "--edition", "2021", "--error-format=json",
         # The corpus is about errors; a lint is a different diagnostic stream and
         # a compiler is free to add one. Capping lints keeps the comparison on
         # what the class is for.
         "--cap-lints=allow", "-o", os.devnull, source],
        capture_output=True, text=True, timeout=300,
    )
    diagnostics = []
    summaries = 0
    for line in done.stderr.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            raw = json.loads(line)
        except json.JSONDecodeError:
            continue
        if raw.get("$message_type") != "diagnostic":
            continue
        code = (raw.get("code") or {}).get("code")
        if not raw.get("spans") and SUMMARY.match(raw.get("message", "")):
            summaries += 1
            continue
        diagnostics.append(normalise(raw, source))
    return {"diagnostics": diagnostics, "summaries": summaries,
            "stderr_sha256": sha256(done.stderr.encode()),
            "stderr_bytes": len(done.stderr),
            "exit": done.returncode}


def normalise(raw, source):
    """One diagnostic with every path relative and the documentation dropped.

    `explanation` is the long doc block attached to a code; it is documentation,
    not a diagnostic, and a compiler that words it differently has not produced a
    different error.
    """
    spans = []
    for span in raw.get("spans", []):
        spans.append({
            "file": os.path.basename(span.get("file_name") or ""),
            "line": span.get("line_start"),
            "column": span.get("column_start"),
            "line_end": span.get("line_end"),
            "column_end": span.get("column_end"),
            "primary": span.get("is_primary"),
            "label": span.get("label"),
        })
    spans.sort(key=lambda s: (s["file"], s["line"] or 0, s["column"] or 0,
                              s["primary"] is True, s["label"] or ""))
    rendered = raw.get("rendered") or ""
    rendered = rendered.replace(os.path.abspath(source), os.path.basename(source))
    rendered = rendered.replace(os.path.dirname(os.path.abspath(source)) + "/", "")
    return {
        "level": raw.get("level"),
        "code": (raw.get("code") or {}).get("code"),
        "message": raw.get("message"),
        "spans": spans,
        "rendered": rendered,
    }


ANNOTATION = re.compile(r"//\s*~(\^+|\|)?\s*(ERROR|WARN|HELP|NOTE)?\s*(E\d{4})?")


def annotations(path):
    """`(line, level, code)` for every `//~ ERROR [E0xxx]` marker in a file.

    compiletest's three forms: a bare `//~` names the line it sits on, `//~^`
    (and `//~^^`) the line above, and `//~|` continues the line the previous
    annotation named. A `NOTE`/`HELP` marker annotates a child of the error
    above it, not an error of its own.
    """
    found = []
    previous = None
    with open(path, encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    for number, line in enumerate(lines, start=1):
        marker = ANNOTATION.search(line)
        if not marker:
            continue
        level = marker.group(2) or "ERROR"
        code = marker.group(3)
        offset = marker.group(1) or ""
        if offset.startswith("|"):
            at = previous if previous is not None else number
        elif offset.startswith("^"):
            at = number - len(offset)
        else:
            at = number
        previous = at
        found.append((at, level, code))
    return found


def annotations_met(expected, outcome):
    """Does the outcome account for every annotation, and nothing else?

    An annotation that names no code (`//~ ERROR expected function`) matches any
    code on that line; one that names a code must see it. Both lists are
    multisets: a line can carry two annotated errors.
    """
    remaining = list(outcome)
    for line, level, code in expected:
        for index, row in enumerate(remaining):
            if row[0] == line and row[1] == level and (code is None or row[2] == code):
                remaining.pop(index)
                break
        else:
            return False
    return not remaining


def outcome_of(result):
    """`(line, level, code)` for every error that carries a span.

    The `For more information about this error…` footer is a `failure-note`
    with no span; it is in the compared diagnostic list but it is not a finding
    about the program, so it cannot satisfy or break an annotation.
    """
    rows = []
    for diagnostic in result["diagnostics"]:
        primaries = [span for span in diagnostic["spans"] if span["primary"]]
        line = primaries[0]["line"] if primaries else None
        level = (diagnostic["level"] or "").upper()
        if line is None or level != "ERROR":
            continue
        rows.append((line, level, diagnostic["code"]))
    return sorted(rows, key=lambda row: (row[0] or 0, row[1], row[2] or ""))


def diag_suite(reference, candidate):
    files = sorted(name for name in os.listdir(DIAGNOSTICS) if name.endswith(".rs"))
    rows = []
    for name in files:
        source = os.path.join(DIAGNOSTICS, name)
        left = run_diagnostics(reference, source)
        right = run_diagnostics(candidate, source)
        expected = [(line, level, code) for line, level, code in annotations(source)
                    if level in ("ERROR", "WARN")]
        got = outcome_of(left)
        codes = {row[2] for row in got if row[2]}
        row = {
            "case": name,
            "annotated": len(expected),
            "diagnostics": len(left["diagnostics"]),
            "codes": sorted(codes),
            "annotations_match": annotations_met(expected, got),
            "identical": left["diagnostics"] == right["diagnostics"],
            "stderr_identical": left["stderr_sha256"] == right["stderr_sha256"],
            "reference_stderr_sha256": left["stderr_sha256"],
            "candidate_stderr_sha256": right["stderr_sha256"],
        }
        if not row["identical"]:
            row["difference"] = first_diagnostic_difference(left["diagnostics"],
                                                            right["diagnostics"])
        rows.append(row)
    mismatched = [row for row in rows if not row["annotations_match"]]
    differing = [row for row in rows if not row["identical"]]
    return {
        "suite": "diag",
        "cases": len(rows),
        "classes": len({code for row in rows for code in row["codes"]}),
        "annotations_match": len(rows) - len(mismatched),
        "identical": len(rows) - len(differing),
        "differing": len(differing),
        "rows": rows,
        "ok": bool(rows) and not differing and not mismatched,
    }


def first_diagnostic_difference(left, right):
    for index in range(max(len(left), len(right))):
        want = left[index] if index < len(left) else None
        got = right[index] if index < len(right) else None
        if want != got:
            return {"index": index, "reference": summarise(want), "candidate": summarise(got)}
    return None


def summarise(diagnostic):
    if diagnostic is None:
        return "<missing>"
    primary = next((span for span in diagnostic["spans"] if span["primary"]), None)
    where = (f"{primary['file']}:{primary['line']}:{primary['column']}"
             if primary else "<no span>")
    return f"{diagnostic['level']}[{diagnostic['code']}] {diagnostic['message']} at {where}"


# --- the upstream UI subset --------------------------------------------------


def ui_sources(count, tag=UI_TAG, index=UI_INDEX, refresh=False):
    """Fetch `count` rustc UI tests at `tag`, cached, and say what it cost."""
    cache = os.path.join(UI_CACHE, tag)
    os.makedirs(cache, exist_ok=True)
    manifest = os.path.join(cache, "manifest.json")
    if refresh or not os.path.exists(manifest):
        url = (f"https://api.github.com/repos/rust-lang/rust/contents/{index}?ref={tag}")
        try:
            with urllib.request.urlopen(url, timeout=60) as response:
                listing = json.load(response)
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as err:
            return {"ok": False, "error": f"listing {index}@{tag} failed: {err}", "files": []}
        names = [entry["name"] for entry in listing
                 if entry.get("type") == "file" and entry["name"].endswith(".rs")]
        with open(manifest, "w") as handle:
            json.dump({"tag": tag, "index": index, "names": names}, handle, indent=2)
    with open(manifest) as handle:
        names = json.load(handle)["names"]

    files = []
    bytes_total = 0
    it = iter(names)
    skipped = []
    while len(files) < count:
        name = next(it, None)
        if name is None:
            break
        path = os.path.join(cache, name)
        if not os.path.exists(path):
            url = f"https://raw.githubusercontent.com/rust-lang/rust/{tag}/{index}/{name}"
            try:
                with urllib.request.urlopen(url, timeout=60) as response:
                    payload = response.read()
            except (urllib.error.URLError, TimeoutError) as err:
                skipped.append({"file": name, "why": f"download failed: {err}"})
                continue
            with open(path, "wb") as handle:
                handle.write(payload)
            bytes_total += len(payload)
        with open(path, encoding="utf-8", errors="replace") as handle:
            text = handle.read()
        if "aux-build" in text or "needs-llvm" in text or "ignore-" in text:
            skipped.append({"file": name, "why": "needs an auxiliary crate or a build feature"})
            continue
        flags = [line.split("compile-flags:", 1)[1].strip()
                 for line in text.splitlines() if "//@ compile-flags:" in line]
        if any("-Z" in flag or "aux" in flag for flag in flags):
            skipped.append({"file": name, "why": "nightly or auxiliary compile flags"})
            continue
        files.append({"name": name, "path": path, "text": text, "flags": flags})
    return {"ok": bool(files), "files": files, "names": len(names),
            "bytes": bytes_total, "skipped": skipped, "tag": tag, "index": index}


def ui_run(compiler, entry, outdir):
    edition = "2021"
    for line in entry["text"].splitlines():
        if "//@ edition:" in line:
            edition = line.split("edition:", 1)[1].strip()
    flags = []
    for flag in entry["flags"]:
        flags.extend(flag.split())
    done = subprocess.run(
        [compiler.path, "--crate-type=lib", "--edition", edition, "--error-format=json",
         "--cap-lints=allow", *flags, "-o", os.devnull, entry["path"]],
        capture_output=True, text=True, timeout=300,
    )
    diagnostics = []
    for line in done.stderr.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            raw = json.loads(line)
        except json.JSONDecodeError:
            continue
        if raw.get("$message_type") != "diagnostic":
            continue
        if not raw.get("spans") and SUMMARY.match(raw.get("message", "")):
            continue
        diagnostics.append(normalise(raw, entry["path"]))
    expected = [(line, level, code) for line, level, code in annotations(entry["path"])
                if level == "ERROR"]
    outcome = sorted(((row[0], row[1], row[2]) for row in _outcome(diagnostics)
                      if row[0] is not None and row[1] == "ERROR"),
                     key=lambda row: (row[0] or 0, row[1], row[2] or ""))
    return {"diagnostics": diagnostics, "outcome": outcome,
            "annotated": len(expected),
            "annotations_match": annotations_met(expected, outcome),
            "exit": done.returncode}


def _outcome(diagnostics):
    rows = []
    for diagnostic in diagnostics:
        primaries = [span for span in diagnostic["spans"] if span["primary"]]
        line = primaries[0]["line"] if primaries else None
        rows.append((line, (diagnostic["level"] or "").upper(), diagnostic["code"]))
    return rows


def ui_suite(reference, candidate, count):
    fetched = ui_sources(count)
    if not fetched["ok"]:
        return {"suite": "ui", "cases": 0, "ok": False,
                "error": fetched.get("error") or "no UI tests fetched",
                "skipped": fetched.get("skipped", [])}
    started = time.monotonic()
    rows = []
    outdir = tempfile.mkdtemp(prefix="equiv-ui-")
    try:
        for entry in fetched["files"]:
            left = ui_run(reference, entry, outdir)
            right = ui_run(candidate, entry, outdir)
            rows.append({
                "case": entry["name"],
                "annotated": left["annotated"],
                "annotations_match": left["annotations_match"],
                "identical": left["diagnostics"] == right["diagnostics"],
                "diagnostics": len(left["diagnostics"]),
            })
    finally:
        shutil.rmtree(outdir, ignore_errors=True)
    wall = round(time.monotonic() - started, 2)
    differing = [row for row in rows if not row["identical"]]
    return {
        "suite": "ui",
        "cases": len(rows),
        "identical": len(rows) - len(differing),
        "differing": len(differing),
        "annotations_match": sum(1 for row in rows if row["annotations_match"]),
        "differing_cases": [row["case"] for row in differing],
        "wall_s": wall,
        "download_bytes": fetched["bytes"],
        "skipped": fetched["skipped"][:10],
        "rows": rows,
        "ok": bool(rows) and not differing,
    }


# --- the harness's own proofs ------------------------------------------------


def null_test(reference, outdir, ui_count):
    """The same compiler against itself: every artifact identical, byte for byte."""
    twin = Compiler(reference.name + "-twin", reference.path)
    cases = [(crate, opt) for crate in sorted(os.listdir(CRATES))
             if crate.endswith(".rs") for opt in (0, 3)]
    objects = []
    for crate, opt in cases:
        source = os.path.join(CRATES, crate)
        left = compile_object(reference, source, opt, outdir, f"null-a-{crate}")
        right = compile_object(twin, source, opt, outdir, f"null-b-{crate}")
        objects.append({"case": f"{crate}@o{opt}",
                        "identical": left["ok"] and right["ok"]
                                     and left["sha256"] == right["sha256"],
                        "sha256": left.get("sha256"), "bytes": left.get("bytes")})
    diagnostics = []
    for name in sorted(os.listdir(DIAGNOSTICS)):
        if not name.endswith(".rs"):
            continue
        source = os.path.join(DIAGNOSTICS, name)
        left = run_diagnostics(reference, source)
        right = run_diagnostics(twin, source)
        diagnostics.append({
            "case": name,
            "identical": left["stderr_sha256"] == right["stderr_sha256"]
                         and left["diagnostics"] == right["diagnostics"],
            "stderr_sha256": left["stderr_sha256"],
            "stderr_bytes": left["stderr_bytes"],
        })
    ui = []
    if ui_count:
        fetched = ui_sources(ui_count)
        if fetched["ok"]:
            for entry in fetched["files"]:
                left = ui_run(reference, entry, outdir)
                right = ui_run(twin, entry, outdir)
                ui.append({"case": entry["name"],
                           "identical": left["diagnostics"] == right["diagnostics"]})
    failing = [row["case"] for row in objects + diagnostics + ui if not row["identical"]]
    return {
        "suite": "null",
        "compiler": reference.identity(),
        "object_cases": len(objects),
        "diagnostic_cases": len(diagnostics),
        "ui_cases": len(ui),
        "objects": objects,
        "diagnostics": diagnostics,
        "ui": ui,
        "identical": not failing,
        "failing": failing,
        "ok": bool(objects and diagnostics) and not failing,
    }


MUTATION = ("0x2a * 7", "0x2a * 8")


def mutation_test(reference, outdir, ui_count):
    """Two mutations, one per half: the harness must catch both."""
    work = tempfile.mkdtemp(prefix="equiv-mutate-")
    try:
        original = os.path.join(CRATES, "arith.rs")
        mutated = os.path.join(work, "arith_mutated.rs")
        with open(original) as handle:
            text = handle.read()
        if MUTATION[0] not in text:
            return {"suite": "mutate", "ok": False,
                    "error": f"the mutation target {MUTATION[0]!r} is not in arith.rs"}
        with open(mutated, "w") as handle:
            handle.write(text.replace(MUTATION[0], MUTATION[1]))
        object_rows = []
        for opt in (0, 3):
            left = compile_object(reference, original, opt, outdir, "mut-base")
            right = compile_object(reference, mutated, opt, outdir, "mut-changed")
            object_rows.append({
                "case": f"arith@o{opt}",
                "caught": left["ok"] and right["ok"]
                          and left["sha256"] != right["sha256"],
                "base_sha256": left.get("sha256"),
                "mutated_sha256": right.get("sha256"),
            })
        diag_case = os.path.join(DIAGNOSTICS, "type_mismatch.rs")
        shifted = os.path.join(work, "type_mismatch_shifted.rs")
        with open(diag_case) as handle:
            lines = handle.read().splitlines(keepends=True)
        for index, line in enumerate(lines):
            if "let n: u32" in line:
                lines[index] = line.replace("let n:", "let  n:")
                break
        with open(shifted, "w") as handle:
            handle.writelines(lines)
        base = run_diagnostics(reference, diag_case)
        moved = run_diagnostics(reference, shifted)
        base_span = next((span for row in base["diagnostics"] for span in row["spans"]
                          if span["primary"]), None)
        moved_span = next((span for row in moved["diagnostics"] for span in row["spans"]
                           if span["primary"]), None)
        column_moved = (base_span is not None and moved_span is not None
                        and base_span["column"] != moved_span["column"]
                        and base_span["line"] == moved_span["line"])
        caught = all(row["caught"] for row in object_rows) and column_moved
        return {
            "suite": "mutate",
            "mutation": {"in": "crates/arith.rs", "from": MUTATION[0], "to": MUTATION[1]},
            "object": object_rows,
            "diagnostic": {
                "case": "type_mismatch.rs",
                "base_span": base_span,
                "shifted_span": moved_span,
                "column_moved": column_moved,
            },
            "caught": caught,
            "ok": caught,
        }
    finally:
        shutil.rmtree(work, ignore_errors=True)


# --- report ------------------------------------------------------------------


def render_text(report):
    lines = [
        "# Equivalence gate",
        "",
        f"reference: {report['reference']['name']} — {report['reference']['version']}",
        f"  binary sha256 {report['reference']['sha256']}",
        f"candidate: {report['candidate']['name']} — {report['candidate']['version']}",
        f"  binary sha256 {report['candidate']['sha256']}",
        f"second compiler: {'yes' if report['second_compiler'] else 'no — both halves are '
                                                             'the reference run against itself'}",
        "",
    ]
    for suite in ("object", "diag", "ui"):
        data = report["suites"].get(suite)
        if data is None:
            continue
        if data.get("error"):
            lines.append(f"{suite:8} unavailable: {data['error']}")
            continue
        lines.append(f"{suite:8} {data['cases']} cases ({data.get('available', data['cases'])} "
                     f"compared), {data['identical']} identical, "
                     f"{data.get('differing', 0)} differing"
                     + (f", {data['unavailable']} unavailable" if data.get("unavailable") else "")
                     + (f", {data['wall_s']} s, {data['download_bytes']} B downloaded"
                        if suite == "ui" else "")
                     + ("  [PASS]" if data["ok"] else "  [FAIL]"))
        for row in data.get("rows", []):
            if row.get("identical", True):
                continue
            prefix = "unavailable" if row.get("verdict") == "unavailable" else "differs"
            if row.get("difference"):
                lines.append(f"    {row['case']}: {prefix} — {row['difference']}")
            elif row.get("diagnosis"):
                lines.append(f"    {row['case']}: {prefix} — {row['diagnosis']}")
            else:
                lines.append(f"    {row['case']}: {prefix} — byte "
                             f"{row['first_difference']['offset']}"
                             f" ({row['reference_bytes']} vs {row['candidate_bytes']} B)")
    null = report.get("null")
    if null:
        lines.append(f"null     {null['object_cases']} object + {null['diagnostic_cases']} "
                     f"diagnostic + {null['ui_cases']} ui cases against itself: "
                     f"{'identical' if null['identical'] else 'DIFFERS'}"
                     f"  [{'PASS' if null['ok'] else 'FAIL'}]")
    mutate = report.get("mutation")
    if mutate:
        lines.append(f"mutate   flipped constant and shifted column: "
                     f"{'caught' if mutate['caught'] else 'MISSED'}  "
                     f"[{'PASS' if mutate['ok'] else 'FAIL'}]")
    lines.append("")
    lines.append(f"gate: {'pass' if report['gate']['ok'] else 'fail'}"
                 + (f" — {', '.join(report['gate']['reasons'])}"
                    if report["gate"]["reasons"] else ""))
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--reference", default=os.environ.get("EQUIV_RUSTC", "rustc"),
                    help="the reference compiler: a path, or NAME=PATH")
    ap.add_argument("--candidate", action="append", default=None,
                    help="the compiler under test: a path or NAME=PATH; repeatable. "
                         "Omitted: the reference, run as the harness's own smoke test")
    ap.add_argument("--suite", default="all", help="comma separated: " + ",".join(SUITES))
    ap.add_argument("--ui-count", type=int, default=12, help="UI tests to fetch")
    ap.add_argument("--out", help="directory for equiv.json and the object files")
    ap.add_argument("--budget-s", type=float, default=1800)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    started = time.monotonic()

    suites = [s.strip() for s in args.suite.split(",") if s.strip()]
    unknown = [s for s in suites if s not in SUITES + ("all",)]
    if unknown:
        fail(f"unknown suite(s): {', '.join(unknown)}")
    if "all" in suites:
        suites = list(SUITES)

    reference = parse_compiler(args.reference, "reference")
    if args.candidate:
        candidates = [parse_compiler(spec, f"candidate{i}")
                      for i, spec in enumerate(args.candidate)]
    else:
        candidates = [reference]
    candidate = candidates[0]
    second = candidate.sha != reference.sha or candidate.path != reference.path

    if not os.path.isdir(CRATES) or not os.listdir(CRATES):
        fail("the object corpus is empty: a gate over zero crates measures nothing")
    if not os.path.isdir(DIAGNOSTICS) or not os.listdir(DIAGNOSTICS):
        fail("the diagnostics corpus is empty: a gate over zero crates measures nothing")

    outdir = args.out or tempfile.mkdtemp(prefix="equiv-")
    os.makedirs(outdir, exist_ok=True)
    keep = bool(args.out)

    report = {
        "reference": reference.identity(),
        "candidate": candidate.identity(),
        "second_compiler": second,
        "corpus": {
            "crates": sorted(os.listdir(CRATES)),
            "diagnostics": sorted(os.listdir(DIAGNOSTICS)),
        },
        "suites": {},
    }
    try:
        if "object" in suites:
            report["suites"]["object"] = object_suite(reference, candidate, outdir)
        if "diag" in suites:
            report["suites"]["diag"] = diag_suite(reference, candidate)
        if "ui" in suites:
            report["suites"]["ui"] = ui_suite(reference, candidate, args.ui_count)
        if "null" in suites:
            report["null"] = null_test(reference, outdir, args.ui_count)
        if "mutate" in suites:
            report["mutation"] = mutation_test(reference, outdir, args.ui_count)
    finally:
        if not keep:
            shutil.rmtree(outdir, ignore_errors=True)

    reasons = []
    for suite, data in report["suites"].items():
        if not data.get("ok"):
            reasons.append(f"{suite} suite "
                           + (data.get("error") or data.get("reason")
                              or f"{data.get('differing', 0)} differing case(s)"))
    if "null" in report and not report["null"]["ok"]:
        reasons.append("the null test did not come back identical")
    if "mutate" in report and not report["mutation"]["ok"]:
        reasons.append("the mutation test was not caught")
    report["gate"] = {"ok": not reasons, "reasons": reasons}
    report["wall_s"] = round(time.monotonic() - started, 2)

    if args.out:
        with open(os.path.join(args.out, "equiv.json"), "w") as handle:
            json.dump(report, handle, indent=2)
            handle.write("\n")
    if args.text:
        print(render_text(report))
    else:
        print(json.dumps(report, indent=2))
    sys.exit(0 if report["gate"]["ok"] else 3)


if __name__ == "__main__":
    main()
