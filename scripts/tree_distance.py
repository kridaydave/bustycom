#!/usr/bin/env python3
"""How far is `bustc` from a real dependency tree?

The end goal is `bustc` standing in for `RUSTC` on a real dependency graph at
10x less peak memory than rustc. The nearest milestone (the 500-line corpus)
does not measure that distance, and a hand-written corpus crate cannot: its
dependency list is empty, so nothing consumes an rlib and nothing expands a
`derive`. This script attempts `fixtures/distance-tree` -- a pinned JSON-to-CSV
CLI, 21 crates from crates.io -- with `RUSTC` naming `bustc`, and records for
every crate whether it compiled or where it first refused, with the `file:line`
of that wall and the construct named in the diagnostic.

Two arms, one tree:

  rustc   the reference. `cargo build` with the installed rustc, wrapped so the
          exact argv cargo passes and each unit's `ru_maxrss` are recorded.
  bustc   the attempt. The same build with `RUSTC` naming the bustc binary, run
          with `--keep-going` so one refusal does not hide the others.

Everything is read from cargo's own machine-readable output (`--message-format
json`), never from the rendered text: a crate's status comes from whether cargo
reported an artifact for it, and a refusal's wall from the diagnostic's `code`
and `span`. `cargo build --message-format=json-render-diagnostics` is the wrong
mode for this -- it prints diagnostics to stderr and emits no
`compiler-message` on stdout, so a parser keyed on it sees a silent, successful
build (measured while writing this script: rustc itself produced one
`build-finished` and nothing else).

  ./scripts/tree_distance.py run                 # one JSON object on stdout
  ./scripts/tree_distance.py run --text          # the summary line and the crate table
  ./scripts/tree_distance.py run --reps 3        # three reference reps, spread reported
  ./scripts/tree_distance.py run --attempt-reps 2 # attempt twice; refuse a count they disagree on
  ./scripts/tree_distance.py wrap LOG -- CMD...  # internal: the measured wrapper

`--attempt-reps` is the determinism check `scripts/crate_census.py` gates on: each
attempt gets a fresh copy of the tree, a fresh `CARGO_TARGET_DIR` and a fresh
`TMPDIR`, and the `determinism` block records both counts and every crate whose
status moved. When they disagree the run exits 2 and `--text` prints the
disagreement instead of the summary line — a census whose rerun disagrees with
itself has no number to publish, only a defect in the instrument to report.

A count on its own is not comparable across shas. `summary.line` is the one line
two runs are compared by -- `N of M compiled at <sha> with <flags> and bustc <md5>`
-- and every fact in it is pinned rather than assumed: the sha and the source
digest come from the build manifest written beside the binary
(`scripts/build_manifest.py`), the md5 from the file itself, and the flags from the
argv cargo actually passed. A binary with no manifest is reported `unpinned` with
the reason, never as this checkout's HEAD: that is how one night's count moved by
one and nobody could say which compiler had produced either number. The artifact's
`master` is null in that case and `master_source` says why, so nothing in it can be
quoted as a measurement of a commit.

The ratio is only stated when both arms finish the tree, or over the crates both
arms compiled; a refused crate has no RSS to compare and the row says so.
Exit 0 when the harness measured the tree (refusals are data, not failures),
3 when the attempt hit the budget, 2 on bad input or a broken harness -- and 2 on a
`--text` run whose binary could not be pinned, because that line is the one a person
pastes into a report as a verdict on a commit.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TREE = os.path.join(ROOT, "fixtures", "distance-tree")
WORK = os.path.join(ROOT, "distance", "work")
ARTIFACT = os.path.join(ROOT, "distance-run.json")


# ---------------------------------------------------------------- the wrapper


def wrap(log_path, argv):
    """Run one compiler invocation and record its argv and its peak RSS.

    Cargo calls `$RUSTC_WRAPPER $RUSTC <args>`; this is that wrapper. `ru_maxrss`
    from `wait4` is the exact high-water mark for the process that just exited,
    which is what makes it claimable on a host where wall time is not.
    """
    import resource

    crate = None
    source = None
    for i, arg in enumerate(argv):
        if arg == "--crate-name" and i + 1 < len(argv):
            crate = argv[i + 1]
        elif arg.startswith("--crate-name="):
            crate = arg.split("=", 1)[1]
        elif not arg.startswith("-") and arg.endswith(".rs") and source is None:
            # The source operand is the first `.rs` path on the line. "The last
            # argument that is not a flag" is what this read before, and `--cap-lints
            # allow` made `allow` the source of every crate cargo passed it to.
            source = arg
    if source:
        source = os.path.abspath(source)

    # Two readings, because they answer different questions. `ru_maxrss` is exact
    # for the process tree and includes the `llc`/`cc` this compiler spawns, which
    # is the honest shape of "what this build step cost". `VmHWM` sampled from
    # /proc is the compiler's own address space, which is what "10x less memory"
    # is a claim about -- a `ru_maxrss` that carries a 48 MiB linker would charge
    # the compiler for its linker.
    started = time.monotonic()
    child = subprocess.Popen(argv)
    status_file = f"/proc/{child.pid}/status"
    own_peak = 0
    while child.poll() is None:
        try:
            with open(status_file) as f:
                for line in f:
                    if line.startswith("VmHWM:"):
                        own_peak = max(own_peak, int(line.split()[1]))
                        break
        except (FileNotFoundError, ProcessLookupError):
            break
        time.sleep(0.005)
    status = child.wait()
    wall = time.monotonic() - started
    tree_peak_kb = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss

    with open(log_path, "a") as log:
        log.write(
            json.dumps(
                {
                    "crate": crate,
                    "source": source,
                    "argv": argv,
                    "wall_s": round(wall, 3),
                    "peak_kb": own_peak,
                    "tree_peak_kb": tree_peak_kb,
                    "exit": status,
                }
            )
            + "\n"
        )
    return status


# ------------------------------------------------------------------- the guns


def sh(cmd, cwd=None, env=None, timeout=3600):
    merged = dict(os.environ)
    merged.update(env or {})
    return subprocess.run(
        cmd, cwd=cwd, env=merged, timeout=timeout, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
    )


def cargo_version():
    out = sh(["cargo", "--version"])
    return out.stdout.strip()


def rustc_version():
    out = sh(["rustc", "--version"])
    return out.stdout.strip()


def git_rev(path):
    out = sh(["git", "-C", path, "rev-parse", "HEAD"])
    return out.stdout.strip() if out.returncode == 0 else None


def compiler_version(binary):
    out = sh([binary, "--version"])
    return (out.stdout or out.stderr).strip()


def provenance(binary):
    """The commit a binary was built from, the digest of its bytes, and what proves it.

    A census that names a sha by reading the checkout's HEAD is guessing when the
    binary came from somewhere else -- which is exactly how a field count moves by
    one overnight with nothing in the artifact to explain it. The pin is the build
    manifest (`scripts/build_manifest.py`) written beside the binary at build time:
    `head_sha` names the commit the build was made from, `binaries[].sha256` proves
    this file is the one that build produced, and `sources.sha256` is a content
    digest over every compiler source the build read, so a rebuild from a dirty tree
    is a different pin at the same commit. No manifest beside the binary, or one
    that describes another file, leaves the sha `None` and says which: the summary
    line then reads `unpinned`, which is a fact a reader can act on.
    """
    path = os.path.abspath(binary)
    target = os.path.dirname(os.path.dirname(path))
    rel = os.path.relpath(path, target)
    with open(path, "rb") as f:
        body = f.read()
    live = hashlib.sha256(body).hexdigest()
    commit = {
        "sha": None,
        "short": None,
        "source": "no build manifest beside the binary",
        "sources_sha256": None,
    }
    manifest_path = os.path.join(target, "build-manifest.json")
    if os.path.exists(manifest_path):
        try:
            with open(manifest_path, encoding="utf-8") as f:
                manifest = json.load(f)
        except (OSError, ValueError) as error:
            commit["source"] = "an unreadable build manifest beside the binary: %s" % error
        else:
            record = next(
                (b for b in (manifest.get("binaries") or []) if b.get("path") == rel), None
            )
            if record is None:
                commit["source"] = "the build manifest beside the binary names no %s" % rel
            elif record.get("sha256") != live:
                commit["source"] = (
                    "the build manifest beside the binary describes another build of %s "
                    "(sha256 %s, this file is %s)"
                    % (rel, str(record.get("sha256"))[:16], live[:16])
                )
            else:
                head_sha = manifest.get("head_sha")
                commit = {
                    "sha": head_sha,
                    "short": head_sha[:9] if head_sha else None,
                    "source": "the build manifest beside the binary",
                    "sources_sha256": (manifest.get("sources") or {}).get("sha256"),
                }
    return {
        "path": path,
        "md5": hashlib.md5(body).hexdigest(),
        "sha256": live,
        "bytes": len(body),
        "mtime": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(os.stat(path).st_mtime)),
        "commit": commit,
    }


def cargo_flags(reference):
    """The build configuration cargo chose, taken from the argv it passed.

    `--cfg` is not a detail: `feature="std"` and `feature="alloc"` decide which
    `cfg!` arms a crate compiles, so they decide which walls are even reachable, and
    two runs whose locks resolved different crate versions differ here without
    either one naming it. Cargo's own probes (`crate` is `None` or `___`) are
    excluded: they ask what the compiler is, they do not build a crate.
    """
    cfgs = {}
    for invocation in reference["invocations"]:
        crate = invocation.get("crate")
        if crate in (None, "___"):
            continue
        for spec in specs(invocation["argv"]):
            if spec.startswith("--cfg "):
                cfgs.setdefault(spec, set()).add(crate)
    return {
        "cfg": [
            {"spec": spec, "crates": len(crates), "names": sorted(crates)}
            for spec, crates in sorted(cfgs.items())
        ]
    }


def refusals(rows):
    """The refusal split: whose wall stopped a crate, its own code or a dependency's.

    `refused` is the compiler reading this crate and stopping. `blocked` is cargo
    never handing the crate over, so no build of it exists and its blocker's wall is
    the one that matters. Reading the two as one number is how a field that lost a
    crate to an unresolved lock looks identical to one that lost it to a compiler
    refusal.
    """
    out = {"own_code": [], "arguments": [], "blocked_behind": [], "unattributed": []}
    for row in rows:
        kind = row.get("refusal")
        if kind in out and kind != "blocked_behind":
            out[kind].append(row["package"])
        elif kind == "blocked_behind":
            out["blocked_behind"].append({"crate": row["package"], "by": row["blocked_by"]})
    return out


def summarise(counted, refusal_split, commit, flags, profile, jobs, md5):
    """The one line two runs are compared by, and the fields behind it.

    Every token is pinned: `<sha>` is the commit the binary's build manifest names
    (or `unpinned`), `<flags>` are the flags cargo passed -- the cfg set and the two
    cargo flags that change what a peak means -- and `<md5>` is the binary's own.
    """
    where = commit["short"] or "unpinned"
    header = " ".join([row["spec"] for row in flags["cfg"]] + ["--profile " + profile, "--jobs %d" % jobs])
    return {
        "line": "%d of %d compiled at %s with %s and bustc %s"
        % (counted["compiled"], counted["crates"], where, header, md5[:8]),
        "compiled": counted["compiled"],
        "crates": counted["crates"],
        "sha": commit["sha"],
        "sha_source": commit["source"],
        "flags": header,
        "bustc_md5": md5,
        "profile": profile,
        "jobs": jobs,
        "refused_own_code": len(refusal_split["own_code"]),
        "refused_arguments": len(refusal_split["arguments"]),
        "blocked_behind_refusal": len(refusal_split["blocked_behind"]),
        "unattributed": len(refusal_split["unattributed"]),
    }


def stage_tree():
    """A fresh copy of the fixture, so two arms never share a target directory."""
    if os.path.isdir(WORK):
        shutil.rmtree(WORK)
    os.makedirs(WORK)
    tree = os.path.join(WORK, "tree")
    shutil.copytree(TREE, tree)
    return tree


def metadata(tree):
    out = sh(["cargo", "metadata", "--format-version", "1", "--offline"], cwd=tree)
    if out.returncode != 0:
        out = sh(["cargo", "metadata", "--format-version", "1"], cwd=tree)
    if out.returncode != 0:
        raise SystemExit(json.dumps({"error": "cargo metadata failed", "stderr": out.stderr[-2000:]}))
    return json.loads(out.stdout)


def lockfile_digest(tree):
    """The lock the build actually resolved, as a content pin.

    Crate *versions* decide which walls exist: a lock that resolved `memchr 2.8.3`
    and one that resolved `2.8.4` are two different fields, and neither `N of M` nor
    the sha says which one was measured.
    """
    path = os.path.join(tree, "Cargo.lock")
    if not os.path.exists(path):
        return None
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def id_names(meta):
    """cargo's package ids, resolved through the metadata rather than parsed.

    A `package_id` looks like `registry+https://...#serde@1.0.230` today and has
    changed shape between cargo releases; the metadata's own `id` is the only
    stable way from one to a readable name.
    """
    return {package["id"]: f"{package['name']} {package['version']}" for package in meta["packages"]}


def package_name(package_id, names):
    if not package_id:
        return ""
    if package_id in names:
        return names[package_id]
    tail = package_id.split("#")[-1]
    return tail.replace("@", " ") if "@" in tail else tail


def wrapper_shim():
    """A path-safe RUSTC_WRAPPER: cargo splits the variable on spaces."""
    path = os.path.join(WORK, "wrap.sh")
    log = os.path.join(WORK, "argv.jsonl")
    with open(path, "w") as f:
        f.write(
            "#!/bin/sh\n"
            f'exec {sys.executable} {os.path.abspath(__file__)} wrap {log} -- "$@"\n'
        )
    os.chmod(path, 0o755)
    return path, log


def build_arm(tag, compiler, tree, profile, jobs, timeout):
    """One `cargo build` of the tree with `compiler` standing where rustc stands."""
    target = os.path.join(WORK, f"target-{tag}")
    shim = os.path.join(WORK, "wrap.sh")
    log = os.path.join(WORK, f"argv-{tag}.jsonl")
    if os.path.exists(log):
        os.remove(log)
    # Each arm gets its own wrapper log, so rewrite the shim rather than share one.
    with open(shim, "w") as f:
        f.write(
            "#!/bin/sh\n"
            f'exec {sys.executable} {os.path.abspath(__file__)} wrap {log} -- "$@"\n'
        )
    os.chmod(shim, 0o755)
    tmp = os.path.join(WORK, f"tmp-{tag}")
    os.makedirs(tmp, exist_ok=True)

    cmd = ["cargo", "build", "--keep-going", "--message-format=json", "--jobs", str(jobs)]
    if profile == "release":
        cmd.append("--release")
    env = {
        "RUSTC": compiler,
        "RUSTC_WRAPPER": shim,
        "CARGO_TARGET_DIR": target,
        "TMPDIR": tmp,
        "CARGO_INCREMENTAL": "0",
    }
    env.pop("RUSTC_WORKSPACE_WRAPPER", None)
    env.pop("RUSTC_BOOTSTRAP", None)
    started = time.monotonic()
    try:
        out = sh(cmd, cwd=tree, env=env, timeout=timeout)
        timed_out = False
        code = out.returncode
        stdout, stderr = out.stdout, out.stderr
    except subprocess.TimeoutExpired as expired:
        timed_out = True
        code = None
        stdout = (expired.stdout or b"").decode() if isinstance(expired.stdout, bytes) else (expired.stdout or "")
        stderr = (expired.stderr or b"").decode() if isinstance(expired.stderr, bytes) else (expired.stderr or "")
    wall = time.monotonic() - started

    messages = []
    for line in stdout.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            messages.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    invocations = []
    if os.path.exists(log):
        with open(log) as f:
            invocations = [json.loads(line) for line in f if line.strip()]
    return {
        "name": tag,
        "compiler": compiler,
        "exit": code,
        "timed_out": timed_out,
        "wall_s": round(wall, 1),
        "messages": messages,
        "invocations": invocations,
        "stderr_tail": stderr[-4000:],
        # Where this arm built, named so a reader can see it was a directory this run
        # created rather than a cache another tree left. `crate_census.py --check`
        # reads these; an arm that built somewhere else has measured another tree's
        # artifacts and its count is not this sha's.
        "target": target,
        "tmp": tmp,
    }


# ---------------------------------------------------------------- classifying


def classify(arm, names, arguments_refused=None):
    """Per-package outcome from cargo's JSON messages, never from rendered text.

    A refusal with no span is not evidence about the command line. A wall inside a
    crate carries no location whenever the stage it stops in has none to point at —
    codegen refusing an item it cannot lower, `heck`'s 12-byte store into an 8-byte
    destination — and it is the crate's wall all the same. Whether the compiler
    refused the *arguments* is a question only the compiler answers, so
    `arguments_refused(package, target)` is asked, and a spanless refusal it does
    not call an argument refusal is the crate's.
    """
    built = {}
    errors = {}
    for message in arm["messages"]:
        reason = message.get("reason")
        package = package_name(message.get("package_id") or "", names)
        if reason == "compiler-artifact":
            target = message.get("target") or {}
            kind = (target.get("kind") or ["?"])[0]
            built.setdefault(package, []).append({"target": target.get("name", "?"), "kind": kind})
        elif reason == "compiler-message":
            inner = message.get("message") or {}
            if inner.get("level") != "error":
                continue
            spans = inner.get("spans") or [{}]
            primary = next((s for s in spans if s.get("is_primary")), spans[0] if spans else {})
            code = (inner.get("code") or {}).get("code")
            spanless = not primary.get("file_name")
            target = (message.get("target") or {}).get("name")
            errors.setdefault(package, []).append(
                {
                    "code": code,
                    "file": primary.get("file_name") or "",
                    "line": primary.get("line_start"),
                    "column": primary.get("column_start"),
                    "message": inner.get("message") or "",
                    "usage": spanless
                    and bool(arguments_refused
                             and arguments_refused(package, target, inner.get("message") or "")),
                }
            )

    # A unit's rlib is only written if its target produced an artifact: the
    # build-script binary is a separate unit, and cargo reports it separately.
    rows = {}
    for package in set(built) | set(errors):
        units = built.get(package, [])
        library = [u for u in units if u["kind"] != "custom-build"]
        refusals = errors.get(package, [])
        source_refusals = [e for e in refusals if not e["usage"]]
        usage_refusals = [e for e in refusals if e["usage"]]
        if library:
            status = "compiled"
        elif refusals:
            status = "refused"
        else:
            status = "blocked"
        first = None
        if source_refusals:
            # The wall a crate meets first: the earliest refusal cargo reported,
            # which is the order the compiler emitted them in.
            first = source_refusals[0]
            if first["file"].endswith("build.rs"):
                first = dict(first, unit="build script")
            else:
                first = dict(first, unit="crate")
        elif usage_refusals:
            first = dict(usage_refusals[0], unit="arguments")
        rows[package] = {
            "package": package,
            "status": status,
            "units": units,
            "build_script": "compiled" if any(u["kind"] == "custom-build" for u in units) else None,
            "errors": len(refusals),
            "source_errors": len(source_refusals),
            "usage_errors": len(usage_refusals),
            "first_wall": first,
        }
    return rows


def refusal_kind(status, blocked_by, arguments=False):
    """Which of the three walls a row met: its own code, its arguments, or a dependency.

    A `refused` row whose argv still refuses a source that cannot fail is the
    compiler refusing the arguments cargo handed it -- a different thing from
    refusing the code, and not this crate's wall at all.
    """
    if status == "compiled":
        return None
    if status == "refused":
        return "arguments" if arguments else "own_code"
    return "blocked_behind" if blocked_by else "unattributed"


PROBE_SOURCE = "fn main() {}\npub fn probe() -> u8 { 1 }\n"


def refuses_arguments(bustc, invocation, tree, scratch, refusal=None):
    """Whether the compiler refuses this command line, asked of the compiler.

    bustc codes a refused argument `BUSTY002`, and a codegen wall with no source
    location to point at carries that same code when the backend named the
    construct and `BUSTY001` when it could not — so code and span together identify
    neither. The compiler does answer the question: a refusal of its own arguments
    never depends on the source it was handed, so the same argv over a trivial
    source compiles, and a wall inside the crate does not follow it there.

    `refusal` is the sentence this crate's own build reported, and when it is given
    the probe has to say **the same thing** to count: a command line can refuse a
    one-line source for a reason that is neither the arguments nor this crate's code
    -- `clap_builder`'s `--extern` rlibs carry an `anstyle` metadata this build
    cannot represent, so its argv refuses the probe with a different sentence --
    and reading "the probe exited non-zero" alone files that crate's dependencies
    under the compiler's command line.
    """
    source = invocation.get("source")
    if not source:
        return False
    args = list(invocation["argv"])
    args[0] = bustc
    out_dir = os.path.join(scratch, "out")
    os.makedirs(out_dir, exist_ok=True)
    probe = os.path.join(scratch, "probe.rs")
    with open(probe, "w") as f:
        f.write(PROBE_SOURCE)
    swapped = False
    for i, arg in enumerate(args):
        if arg.startswith("-"):
            if arg == "--out-dir" and i + 1 < len(args):
                # The probe writes its artifact where it likes: an unwritable
                # `--out-dir` is the build's business, not the argument list's.
                args[i + 1] = out_dir
            elif arg.startswith("--out-dir="):
                args[i] = "--out-dir=" + out_dir
            continue
        if i and os.path.abspath(os.path.join(tree, arg)) == source:
            args[i] = probe
            swapped = True
    if not swapped:
        return False
    out = sh(args, cwd=tree)
    if out.returncode == 0:
        return False
    for line in (out.stderr + out.stdout).splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        inner = message.get("message") or {}
        # The compiler's own JSON carries `message` as a sentence; cargo wraps that
        # same diagnostic one level down in its `compiler-message`.
        if isinstance(inner, str):
            if message.get("level") == "error" and inner:
                if refusal is not None:
                    return inner == refusal
                spans = message.get("spans") or []
                return bool(spans) and not spans[0].get("file_name")
            continue
        spans = inner.get("spans") or []
        if inner.get("level") != "error":
            continue
        if refusal is not None:
            return inner.get("message") == refusal
        if spans and not spans[0].get("file_name"):
            return True
    return False


def argument_refusals(arm, names, bustc, tree):
    """`arguments_refused(package, target)` for an arm: the compiler's answer, asked once.

    A package's build script and its library are separate units with separate
    command lines, so the question is put to the unit that reported the refusal.
    """
    stems = {}
    by_name = {}
    for package in names.values():
        name, version = package.split()
        stems[f"/{name}-{version}/"] = package
        by_name.setdefault(name, package)
    scratch = os.path.join(WORK, "arg-probe")
    answers = {}

    def unit_of(invocation, target=None):
        source = invocation.get("source") or ""
        for stem, package in stems.items():
            if stem in source:
                return package
        return by_name.get(invocation.get("crate") or "")

    def arguments_refused(package, target=None, refusal=None):
        key = (package, target, refusal)
        if key not in answers:
            units = [inv for inv in arm["invocations"] if unit_of(inv) == package]
            invocation = next((inv for inv in units if inv.get("crate") == target), None)
            invocation = invocation or (units[0] if units else None)
            answers[key] = bool(invocation) and refuses_arguments(
                bustc, invocation, tree, scratch, refusal
            )
        return answers[key]

    return arguments_refused


def peaks(arm, names, field="peak_kb"):
    """Per-crate peak resident set, keyed the way the rows are.

    `peak_kb` is the compiler's own address-space high-water mark; `tree_peak_kb`
    is the exact `wait4` reading and includes the `llc` and `cc` it spawned.

    A build-script unit is compiled with `--crate-name build_script_build`, so
    the name alone would merge every crate's build script into one reading. The
    source path names the package (its directory is `<name>-<version>`); the
    root crate falls back to matching its own crate name.
    """
    stems = {}
    by_name = {}
    for package in names.values():
        name, version = package.split()
        stems[f"{name}-{version}"] = package
        by_name.setdefault(name, package)
    by_package = {}
    for invocation in arm["invocations"]:
        peak = invocation.get(field) or 0
        source = invocation.get("source") or ""
        package = None
        # A crate's sources may sit in `<pkg>/src/lib.rs` or in `<pkg>/build.rs`,
        # so the package is the nearest ancestor directory named `<name>-<version>`.
        for part in reversed(source.split(os.sep)[:-1]):
            if part in stems:
                package = stems[part]
                break
        # A crate's own name is spelled with underscores where its package is spelled
        # with hyphens (`--crate-name csv_core` for `csv-core`).
        package = package or by_name.get((invocation.get("crate") or "").replace("_", "-"))
        if package is None:
            continue
        if peak > by_package.get(package, 0):
            by_package[package] = peak
    return by_package




def refused_under(package, rows, nodes, seen=None):
    """The refused crate a blocked package is waiting on, walking its dependencies."""
    seen = seen or set()
    for dep in sorted(nodes.get(package, ())):
        if dep in seen:
            continue
        seen.add(dep)
        if rows.get(dep, {}).get("status") == "refused":
            return dep
        deeper = refused_under(dep, rows, nodes, seen)
        if deeper:
            return deeper
    return None


PASSED_THROUGH = {
    "--crate-name",
    "--crate-type",
    "--edition",
    "--emit",
    "--out-dir",
    "-o",
    "--extern",
}

VALUED = {
    "-C",
    "-L",
    "--target",
    "--cfg",
    "--check-cfg",
    "--json",
    "--error-format",
    "--cap-lints",
    "--force-warn",
    "--sysroot",
    "--target-libdir",
    "--color",
    "--diagnostic-width",
    "-A",
    "-W",
    "-D",
    "-F",
}


def specs(argv):
    """The flag surface of one invocation, one spec per flag-and-value pair."""
    out = []
    i = 0
    while i < len(argv):
        arg = argv[i]
        if arg in VALUED and i + 1 < len(argv):
            out.append(f"{arg} {argv[i + 1]}")
            i += 2
            continue
        if arg.startswith("-") and arg != "-":
            out.append(arg)
        i += 1
    return out


HEX = re.compile(r"^[0-9a-f]{8,}$")


def normalise(spec):
    """A spec without the per-crate values that make two crates' argv differ."""
    tokens = []
    for token in spec.split(" "):
        prefix, _, value = token.rpartition("=")
        stripped = value.lstrip("-")
        if value and HEX.match(stripped):
            tokens.append(f"{prefix}=<hash>")
        elif value and "/" in value and not value.startswith("cfg("):
            tokens.append(f"{prefix}=<path>")
        elif "/" in token and not token.startswith("cfg("):
            tokens.append("<path>")
        else:
            tokens.append(token)
    return " ".join(tokens)


def flag_surface(reference, bustc, tree):
    """What cargo passes, and whether bustc takes each flag.

    The acceptance probe is bustc's own answer, not a reading of its parser: a
    flag is `refused` when the first span of an error is the dummy file (no
    `file_name`), which is how a compiler reports its own arguments. Everything the
    probe cannot read is `unproven` and never `accepted`: an exit with no diagnostic
    at all (a crash, a `SIGSEGV` on the flag), an error whose spans name the source
    it was handed, and an error with no spans. Reading silence as acceptance is how
    a wrong acceptance gets into a census — the table would say the compiler took a
    flag it never looked at.
    """
    # cargo's probe carries a crate name of its own (`___`), so the two calls
    # that are not a crate's build are told apart from a crate's by that name.
    seen = {}
    for invocation in reference["invocations"]:
        crate = invocation.get("crate")
        probe = crate in (None, "___")
        for spec in specs(invocation["argv"]):
            bucket = seen.setdefault(normalise(spec), {"crates": set(), "probe": False})
            if probe:
                bucket["probe"] = True
            else:
                bucket["crates"].add(crate)

    probe_dir = os.path.join(WORK, "flag-probe")
    os.makedirs(probe_dir, exist_ok=True)
    source = os.path.join(probe_dir, "probe.rs")
    with open(source, "w") as f:
        f.write("pub fn probe() -> u8 { 1 }\n")

    table = []
    for key in sorted(seen):
        head = key.split(" ")[0]
        row = {"spec": key, "crates": len(seen[key]["crates"]), "probe": seen[key]["probe"]}
        if head in PASSED_THROUGH or "<path>" in key or "<hash>" in key:
            row["bustc"] = "not probed"
        else:
            cmd = [
                bustc,
                "--crate-name",
                "probe",
                "--crate-type",
                "lib",
                "--emit=metadata",
                "--out-dir",
                probe_dir,
                "--error-format=json",
            ] + key.split(" ") + [source]
            out = sh(cmd)
            # A zero exit and no error is the only thing that reads as acceptance.
            verdict = "accepted" if out.returncode == 0 else "unproven"
            for line in out.stdout.splitlines():
                if not line.startswith("{"):
                    continue
                try:
                    message = json.loads(line)
                except json.JSONDecodeError:
                    continue
                inner = message.get("message") or {}
                if inner.get("level") != "error":
                    continue
                spans = inner.get("spans") or []
                if spans and not spans[0].get("file_name"):
                    verdict = "refused"
                elif verdict == "accepted":
                    verdict = "unproven"
            row["bustc"] = verdict
        table.append(row)
    return table


def consumable(rows, nodes):
    """Which compiled crates had a dependent that also compiled.

    Reading an rlib is proven, not assumed: a dependent that compiled after
    `--extern dep=libdep.rlib` parsed this compiler's metadata and resolved its
    items. A dependent that refused somewhere else proves less, and is not
    counted here.
    """
    compiled = {p for p, r in rows.items() if r["status"] == "compiled"}
    out = {}
    for package in compiled:
        users = sorted(
            name for name, deps in nodes.items() if package in deps and name in compiled
        )
        out[package] = {"consumed_by": users, "consumable": bool(users)}
    return out


def graph(meta, names):
    """name -> the names it depends on, from the resolver's own edges."""
    nodes = {}
    resolved = meta.get("resolve") or {}
    for node in resolved.get("nodes", []):
        nodes[names[node["id"]]] = {names[d] for d in node.get("dependencies", []) if d in names}
    return nodes


# ------------------------------------------------------------------- the run


def run(args):
    if not os.path.isdir(TREE):
        raise SystemExit(json.dumps({"error": f"no tree at {TREE}"}))
    bustc = args.bustc
    if bustc is None:
        for candidate in ("debug", "release"):
            path = os.path.join(ROOT, "compiler", "target", candidate, "bustc")
            if os.path.exists(path):
                bustc = path
                break
    if not bustc or not os.path.exists(bustc):
        raise SystemExit(
            json.dumps({"error": "no bustc binary; build one with `cd compiler && cargo build -p busty-driver`"})
        )

    tree = stage_tree()
    meta = metadata(tree)
    names = id_names(meta)
    nodes = graph(meta, names)

    # Every rep builds into a fresh target directory, so a rep recompiles the
    # tree: a reused directory reports "fresh" and measures nothing.
    arms = [
        build_arm(
            "rustc" if args.reps == 1 else "rustc-r%d" % rep,
            shutil.which(args.rustc_compiler),
            tree,
            args.profile,
            args.jobs,
            args.timeout,
        )
        for rep in range(args.reps)
    ]
    reference = arms[0]
    reference_rows = classify(reference, names)
    reference_peaks = peaks(reference, names)

    # The attempt, `--attempt-reps` times. A rerun at one sha is how a census proves
    # the count is the tree's and not the instrument's: every rep gets its own tree
    # copy, its own `CARGO_TARGET_DIR` and its own `TMPDIR` (`stage_tree` wipes the
    # work directory between calls), so a rep that agrees did so from nothing.
    attempt_reps = max(1, args.attempt_reps)
    attempts = [
        build_arm(
            "bustc" if attempt_reps == 1 else "bustc-r%d" % rep,
            os.path.abspath(bustc),
            tree,
            args.profile,
            args.jobs,
            args.timeout,
        )
        for rep in range(attempt_reps)
    ]
    attempt = attempts[0]
    attempt_rows = classify(
        attempt, names, argument_refusals(attempt, names, os.path.abspath(bustc), tree)
    )
    attempt_peaks = peaks(attempt, names)
    # Only the *status* is compared: a rep that compiled a crate and reported the same
    # wall in another sentence is the same field. The probes are not re-run per rep --
    # they answer what classed a refusal, not whether the crate compiled.
    rep_status = [
        {package: row["status"] for package, row in (attempt_rows if index == 0
                                                    else classify(arm, names)).items()}
        for index, arm in enumerate(attempts)
    ]

    packages = set(reference_rows) | set(attempt_rows)
    rows = {}
    for package in sorted(packages):
        ref = reference_rows.get(package, {"status": "blocked"})
        got = attempt_rows.get(package, {"status": "blocked"})
        blocked_by = refused_under(package, attempt_rows, nodes) if got["status"] == "blocked" else None
        rows[package] = {
            "package": package,
            "status": got["status"],
            # The compiler answered whether this crate's refusals were its own
            # arguments, so the class follows from what `classify` recorded.
            "refusal": refusal_kind(
                got["status"], blocked_by,
                bool(got.get("usage_errors")) and not got.get("source_errors"),
            ),
            "rustc_status": ref["status"],
            "first_wall": got.get("first_wall"),
            "build_script": got.get("build_script"),
            "errors": got.get("errors", 0),
            "blocked_by": blocked_by,
            "rustc_peak_kb": reference_peaks.get(package),
            "bustc_peak_kb": attempt_peaks.get(package),
        }

    counted = {
        "crates": len(rows),
        "compiled": sum(1 for r in rows.values() if r["status"] == "compiled"),
        "refused": sum(1 for r in rows.values() if r["status"] == "refused"),
        "blocked": sum(1 for r in rows.values() if r["status"] == "blocked"),
        "attempted": sum(1 for r in rows.values() if r["status"] in ("compiled", "refused")),
    }
    split = refusals([rows[p] for p in sorted(rows)])
    reachable = consumable({p: r for p, r in attempt_rows.items()}, nodes)

    # A count is a number a person quotes, so it has to be a number the instrument
    # reproduces. One rep cannot fail this; two can, and when they disagree the
    # difference is in the instrument (a cached artifact, a shared target directory,
    # a race) and not in the tree -- so no count is published.
    differing = sorted(
        package
        for package in set().union(*rep_status)
        if len({rep.get(package) for rep in rep_status}) > 1
    )
    determinism = {
        "reps": attempt_reps,
        "agree": not differing,
        "counts": [sum(1 for status in rep.values() if status == "compiled") for rep in rep_status],
        "differing": [
            {"package": package, "statuses": [rep.get(package) for rep in rep_status]}
            for package in differing
        ],
        "targets": [os.path.relpath(arm["target"], ROOT) for arm in attempts],
    }

    ref_peak = max(reference_peaks.values()) if reference_peaks else None
    got_peak = max(attempt_peaks.values()) if attempt_peaks else None
    # `both` is the crates *both* arms compiled, so the reference side decides a
    # row as well as the attempt: a crate the reference never built has no
    # denominator, and pairing it with the attempt's peak would compare two
    # different programs.
    both = [
        (r["rustc_peak_kb"], r["bustc_peak_kb"])
        for r in rows.values()
        if r["status"] == "compiled" and r["rustc_status"] == "compiled"
        and r["rustc_peak_kb"] and r["bustc_peak_kb"]
    ]
    # A whole-tree ratio needs both arms to have finished the tree, which is the
    # module's own rule. `counted` is the attempt's count, so on its own it says
    # only that bustc finished: a reference arm killed at its budget, or one that
    # never built a crate the attempt did, would otherwise publish a tree ratio
    # whose denominator is a partial build's peak.
    finished = (not reference["timed_out"] and reference["exit"] == 0
                and all(r["rustc_status"] == "compiled" for r in rows.values()))
    ratio = None
    if counted["crates"] and counted["compiled"] == counted["crates"] and ref_peak and got_peak and finished:
        ratio = {
            "scope": "the whole tree",
            "crates": counted["crates"],
            "rustc_peak_kb": ref_peak,
            "bustc_peak_kb": got_peak,
            "ratio": round(ref_peak / got_peak, 2),
        }
    elif both:
        ratio = {
            "scope": "%d crate%s both arms compiled" % (len(both), "" if len(both) == 1 else "s"),
            "crates": len(both),
            "rustc_peak_kb": max(p[0] for p in both),
            "bustc_peak_kb": max(p[1] for p in both),
            "ratio": round(max(p[0] for p in both) / max(p[1] for p in both), 2),
        }

    spread = None
    if args.reps > 1:
        readings = [max(peaks(a, names).values()) for a in arms if peaks(a, names)]
        spread = {"reps": args.reps, "peak_kb": readings, "spread_pct": round(100.0 * (max(readings) - min(readings)) / max(readings), 1)}

    binary = provenance(os.path.abspath(bustc))
    passed = cargo_flags(reference)
    checkout = git_rev(ROOT)
    binary["commit"]["checkout"] = checkout
    binary["commit"]["checkout_matches"] = binary["commit"]["sha"] == checkout if binary["commit"]["sha"] else None
    # The artifact's own `master` field is what a reader quotes, and a binary with no
    # manifest was built at some commit no file in hand names -- so it is nulled rather
    # than filled with this checkout's HEAD, which is how a stale binary's walls get
    # pasted into a report as master's. `master_source` carries the reason.
    pinned = binary["commit"]["sha"] is not None

    result = {
        "tree": {
            "path": os.path.relpath(TREE, ROOT),
            "packages": len(meta["packages"]),
            "external": len(meta["packages"]) - 1,
            "lockfile": os.path.exists(os.path.join(TREE, "Cargo.lock")),
            "lockfile_sha256": lockfile_digest(tree),
        },
        "cargo": cargo_version(),
        "rustc": rustc_version(),
        "cargo_probe": [
            inv["argv"] for inv in reference["invocations"] if inv.get("crate") in (None, "___")
        ][:3],
        "flags": flag_surface(reference, os.path.abspath(bustc), tree),
        "cargo_flags": passed,
        "profile": args.profile,
        "jobs": args.jobs,
        "bustc": {
            "path": os.path.relpath(os.path.abspath(bustc), ROOT),
            "version": compiler_version(os.path.abspath(bustc)),
            "build": "release" if "/release/" in os.path.abspath(bustc) else "debug",
            "md5": binary["md5"],
            "sha256": binary["sha256"],
            "bytes": binary["bytes"],
            "mtime": binary["mtime"],
            "commit": binary["commit"],
        },
        "master": checkout if pinned else None,
        "master_source": "the build manifest beside the binary" if pinned
                         else "no build manifest beside the binary: this run names no commit",
        "summary": summarise(counted, split, binary["commit"], passed, args.profile, args.jobs, binary["md5"]),
        "counts": counted,
        "refusals": split,
        "rows": [rows[p] for p in sorted(rows)],
        "consumable": reachable,
        "peaks_kb": {"rustc": ref_peak, "bustc": got_peak},
        "tree_peaks_kb": {
            "rustc": max(peaks(reference, names, "tree_peak_kb").values() or [0]),
            "bustc": max(peaks(attempt, names, "tree_peak_kb").values() or [0]),
        },
        "ratio": ratio,
        "noise": spread,
        "attempt": {
            "exit": attempt["exit"],
            "timed_out": attempt["timed_out"],
            "wall_s": attempt["wall_s"],
            "crates_measured": len(attempt_rows),
            "target": os.path.relpath(attempt["target"], ROOT),
            "tmp": os.path.relpath(attempt["tmp"], ROOT),
        },
        "determinism": determinism,
        "reference": {"exit": reference["exit"], "timed_out": reference["timed_out"],
                      "wall_s": reference["wall_s"]},
    }
    if counted["attempted"] == 0:
        # A gate that passes an empty plan is a red result wearing green.
        result["error"] = "the attempt measured no crate at all"
        return result, 2
    if attempt["timed_out"]:
        return result, 3
    if not determinism["agree"]:
        # Broken instrument, not a broken tree: `--text` prints the disagreement
        # instead of the summary line, so no count is published from this run.
        result["error"] = (
            "the attempt disagrees with itself across %d reps at one sha (%s)"
            % (determinism["reps"],
               ", ".join("%s %s" % (row["package"], "/".join(str(s) for s in row["statuses"]))
                         for row in determinism["differing"])))
        return result, 2
    return result, 0


def text(result):
    det = result.get("determinism") or {}
    if det.get("reps", 1) > 1 and not det.get("agree", True):
        # The one case where no count is published at all: two attempts at one sha
        # disagree, so the number belongs to the instrument's mood and not to the
        # tree. Saying which crates moved is the whole value of the run.
        lines = [
            "THE INSTRUMENT DISAGREES WITH ITSELF: %d attempts at one sha compiled %s"
            % (det["reps"], " / ".join("%d crates" % count for count in det["counts"])),
        ]
        for row in det["differing"]:
            lines.append("  %s: %s" % (row["package"], " then ".join(str(s) for s in row["statuses"])))
        lines.append(
            "No count is published from this run. Every rep gets a fresh tree, `CARGO_TARGET_DIR` "
            "and `TMPDIR`, so a crate that moved between two reps of one sha is a defect in this "
            "measurement or in the host, never a crate that changed."
        )
        return "\n".join(lines)
    lines = []
    summary = result["summary"]
    lines.append(summary["line"])
    if summary["sha"] is None:
        lines.append(
            "UNPINNED: %s. This run names no commit, so the line above is not a verdict on "
            "this checkout and must not be quoted as one; the count is comparable only with "
            "another run of the same binary (bustc %s)."
            % (summary["sha_source"], result["bustc"]["md5"][:8])
        )
    elif result["bustc"]["commit"].get("checkout_matches") is False:
        lines.append(
            "the binary was built at %s and this checkout is %s: the measurement describes the binary."
            % (summary["sha"][:9], str(result["master"])[:9])
        )
    split = result["refusals"]
    refusals_line = "%d refused this crate's own code" % len(split["own_code"])
    if split["arguments"]:
        refusals_line += ", %d refused the compiler's own arguments" % len(split["arguments"])
    refusals_line += ", %d blocked behind another crate's refusal" % len(split["blocked_behind"])
    if split["unattributed"]:
        refusals_line += ", %d blocked with no refused dependency named" % len(split["unattributed"])
    lines.append(refusals_line + ".")
    lines.append("")
    lines.append(
        "| crate | status | first wall | line | construct | consumable |"
    )
    lines.append("| --- | --- | --- | --- | --- | --- |")
    for row in result["rows"]:
        wall = row.get("first_wall") or {}
        file = os.path.basename(wall.get("file") or "")
        construct = (wall.get("message") or "").replace("|", "\\|")
        if len(construct) > 96:
            construct = construct[:93] + "..."
        consumed = result["consumable"].get(row["package"], {})
        mark = "-" if row["status"] != "compiled" else ("yes" if consumed.get("consumable") else "unproven")
        where = f"{file}:{wall.get('line')}" if file else "-"
        status = row["status"]
        if row.get("refusal") == "arguments":
            status += " (its arguments)"
        elif row.get("refusal") == "blocked_behind":
            status += " (behind %s)" % str(row.get("blocked_by") or "?").split(" ")[0]
        elif row.get("refusal") == "unattributed":
            status += " (no dependency named)"
        if row.get("build_script") == "compiled" and row["status"] != "compiled":
            status += " (build script compiled)"
        cells = [row["package"], status, where, construct or "-", mark]
        lines.append("| " + " | ".join(str(c).replace("|", "\\|") for c in cells) + " |")
    counts = result["counts"]
    lines.append("")
    lines.append(
        "%d crates, %d compiled, %d refused, %d blocked by a refused dependency."
        % (counts["crates"], counts["compiled"], counts["refused"], counts["blocked"])
    )
    if result["ratio"]:
        ratio = result["ratio"]
        lines.append(
            "peak RSS: rustc %.1f MiB vs bustc %.1f MiB over %s = %.2fx"
            % (
                ratio["rustc_peak_kb"] / 1024,
                ratio["bustc_peak_kb"] / 1024,
                ratio["scope"],
                ratio["ratio"],
            )
        )
    else:
        lines.append("peak RSS ratio: not available, the attempt did not finish a comparable set of crates.")
    lines.append("")
    lines.append("| cargo passes | crates | bustc |")
    lines.append("| --- | --- | --- |")
    for flag in result["flags"]:
        count = "-" if flag["probe"] and not flag["crates"] else flag["crates"]
        lines.append(f"| `{flag['spec']}` | {count} | {flag['bustc']} |")
    lines.append("")
    lines.append("`not probed` is structural (a per-crate path or hash, or a flag cargo's own command line "
                 "carries); `accepted` is a clean exit with no error; `refused` is an error whose first span "
                 "is the compiler's own arguments; `unproven` is a probe that exited non-zero without saying "
                 "the flag was the problem, and is never read as acceptance.")
    return "\n".join(lines)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "wrap":
        log_path = sys.argv[2]
        rest = sys.argv[3:]
        if rest and rest[0] == "--":
            rest = rest[1:]
        return wrap(log_path, rest)

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command")
    runner = sub.add_parser("run", help="attempt the tree and print the measurement")
    runner.add_argument("--bustc", default=None, help="the bustc binary to stand in for rustc")
    runner.add_argument("--rustc-compiler", default="rustc", help="the reference compiler")
    runner.add_argument("--profile", default="release", choices=["dev", "release"])
    runner.add_argument("--jobs", type=int, default=1, help="cargo jobs; 1 keeps peak RSS comparable")
    runner.add_argument("--reps", type=int, default=1, help="reference reps, for a noise reading")
    runner.add_argument(
        "--attempt-reps",
        type=int,
        default=1,
        help="attempt the tree this many times and refuse a count the reps disagree on",
    )
    runner.add_argument("--timeout", type=int, default=1800)
    runner.add_argument("--text", action="store_true")
    runner.add_argument("--compact", action="store_true")
    args = parser.parse_args()
    if args.command != "run":
        parser.print_help()
        return 2

    result, code = run(args)
    with open(ARTIFACT, "w") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    if args.text and code == 0 and result["summary"]["sha"] is None:
        # A `--text` run is the one a person pastes into a report, so an unpinned one
        # exits non-zero rather than printing a count beside no commit. The JSON still
        # writes, with `master` null and the reason in `master_source`.
        code = 2
    if args.text:
        print(text(result))
    else:
        json.dump(result, sys.stdout, indent=None if args.compact else 2)
        sys.stdout.write("\n")
    return code


if __name__ == "__main__":
    sys.exit(main())
