#!/usr/bin/env python3
"""A `RUSTC_WRAPPER` that records what each crate's own rustc cost.

cargo invokes this as `rustc_wrap.py <rustc> <args...>`. We fork the real
compiler and take `ru_maxrss` from `wait4`, which is that process's own
high-water mark as the kernel kept it — exact, not sampled. rustc's reaped
children fold into the same number (the kernel folds `RUSAGE_CHILDREN` maxima
into `wait4`'s rusage), so the final `cc` link of the release binary is
attributed to the crate that invoked it rather than lost.

One JSON object per line, appended with `O_APPEND` in a single `write` so two
concurrent rustc invocations cannot interleave a line. Nothing is written when
`DENOM_CRATE_LOG` is unset: the wrapper is then a pass-through, so the same
script can sit in `RUSTC_WRAPPER` on a host that only wants a build.

Per-crate peaks are not the build peak. They are recorded because their
distribution names the crates that dominate; the build peak is what the tree
sampler reads while they are alive together.
"""

import hashlib
import json
import os
import signal
import sys
import time


def arg_value(argv, flag):
    try:
        return argv[argv.index(flag) + 1]
    except (ValueError, IndexError):
        return None


def arg_values(argv, flag):
    out = []
    for i, a in enumerate(argv):
        if a == flag and i + 1 < len(argv):
            out.append(argv[i + 1])
    return out


def unit_hint(argv):
    """A build script is invoked as `build_script_build` for every package.

    cargo puts each one under `target/<profile>/build/<package>-<hash>/`, so the
    directory names the package the script belongs to and two dozen build
    scripts do not collapse into one row.
    """
    out_dir = arg_value(argv, "--out-dir")
    if not out_dir:
        return None
    parts = [p for p in out_dir.replace("\\", "/").split("/") if p]
    for i, part in enumerate(parts):
        if part == "build" and i + 1 < len(parts):
            name = parts[i + 1].rsplit("-", 1)[0]
            return name or None
    return None


def opt_level(argv):
    for a in argv:
        if a.startswith("-C") and "opt-level=" in a:
            return a.split("opt-level=", 1)[1]
        if a.startswith("opt-level="):
            return a.split("opt-level=", 1)[1]
    return None


def main():
    argv = sys.argv[1:]
    if not argv:
        sys.stderr.write("rustc_wrap.py: no compiler given\n")
        return 2
    log = os.environ.get("DENOM_CRATE_LOG")
    if not log:
        # cargo hands us the compiler as it was named (`rustc`, not a path),
        # so the lookup has to go through PATH.
        os.execvpe(argv[0], argv, os.environ)

    t0 = time.perf_counter_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.execvpe(argv[0], argv, os.environ)
        finally:
            os._exit(127)
    _, status, ru = os.wait4(pid, 0)
    wall_ms = (time.perf_counter_ns() - t0) / 1e6

    code = os.waitstatus_to_exitcode(status) if hasattr(os, "waitstatus_to_exitcode") else 0
    crate = arg_value(argv, "--crate-name") or "?"
    # Cargo asks the compiler questions (`-vV`, `--print=file-names` with the
    # placeholder crate name `___`) that compile nothing. They are recorded and
    # counted apart, never as a crate that was built.
    probe = (crate == "?" or crate == "___"
             or any(a.startswith("--print") or a == "-vV" for a in argv[1:]))
    argv_sha = hashlib.sha256("\x00".join(argv[1:]).encode()).hexdigest()[:16]
    hint = unit_hint(argv)
    rec = {
        "arm": os.environ.get("DENOM_ARM", "unknown"),
        "crate": f"build_script:{hint}" if (crate == "build_script_build" and hint) else crate,
        "package": hint,
        "types": arg_values(argv, "--crate-type"),
        "opt": opt_level(argv),
        "maxrss_kb": ru.ru_maxrss,
        "wall_ms": round(wall_ms, 1),
        "exit": code,
        "probe": probe,
        "argv_sha": argv_sha,
    }
    line = (json.dumps(rec, separators=(",", ":")) + "\n").encode()
    fd = os.open(log, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
    try:
        os.write(fd, line)
    finally:
        os.close(fd)

    if status & 0x7F:
        sig = status & 0x7F
        signal.signal(sig, signal.SIG_DFL)
        os.kill(os.getpid(), sig)
    return code


if __name__ == "__main__":
    sys.exit(main())
