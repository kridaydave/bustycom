#!/usr/bin/env python3
"""Hello scale, both arms, for the claims that are about bytes and CPU, not memory.

Forge publishes "20-52% smaller binaries" and "3.1x less CPU on cold builds".
Both are checkable with the instrument already here, at the smallest rung, where
a whole-program build is a few hundred milliseconds and the ladder's 10k rung is
the closest thing it has to a cold build:

  * the executable `fn main() { println!("hello from forge"); }` produces, per arm,
    and the rlib the 10k rung produces (the ladder's own artifact);
  * CPU seconds from `wait4` on each arm, which is what "cold-build CPU" means.

Their 89 MB vs 232 MB row is not in this file because it is not a measurement of
this kind: it is the size of the `rustc` binary they produced with their backend
against the one LLVM produced. A compiler's own image is not a build's memory and
not a build's product.

Exit 0 when both arms produced an executable, 2 when one did not.
"""

import argparse
import os
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(HERE, "scripts"))
import forge_measure as fm  # noqa: E402

OUT = os.path.join(HERE, "results", "hello.json")
SOURCE = 'fn main() { println!("hello from forge"); }\n'


def cmd_run(args):
    pin = fm.read_json(fm.PIN)
    problems = fm.verify_pin(pin, list(fm.ARMS))
    if problems:
        raise SystemExit("; ".join(problems))
    host = fm.host_base()
    # The page prints one hello row per host the ladder measured, with a grade beside
    # it. A device run of the same source has no grade and would replace the CI row's
    # ratio, so it lands in its own file and the published artifact is not touched.
    out = OUT if host == "ci" else os.path.join(HERE, "results", f"{host}-hello.json")
    artifact = (fm.read_json(out) if (args.merge and os.path.exists(out))
                else {"experiment": "forge-hello", "runs": []})
    work = tempfile.mkdtemp(prefix="forge-hello-")
    src = os.path.join(work, "hello.rs")
    with open(src, "w") as f:
        f.write(SOURCE)
    arms_src = os.path.join(HERE, "results", f"{host}-hello.rs")
    with open(arms_src, "w") as f:
        f.write(SOURCE)
    row = {"host": host, "source_sha256": fm.sha256_file(src),
           "source": os.path.relpath(arms_src, HERE), "arms": {}}
    errors = []
    for arm in fm.ARMS:
        env = fm.arm_env(arm, pin)
        exe = os.path.join(work, f"hello-{arm}")
        rec = fm.run_under_sampler([env["RUSTC"], "--edition", "2024", src, "-o", exe],
                                   ROOT, env, os.path.join(work, f"{arm}.stderr"), 600)
        rec["exe_bytes"] = os.path.getsize(exe) if os.path.exists(exe) else 0
        rec["compiler"] = fm.compiler_line(env)
        rec["identity"] = fm.arm_identity(arm, pin)
        if rec["exit"] != 0 or not rec["exe_bytes"]:
            errors.append(f"{arm}: hello did not build (exit {rec['exit']})")
        row["arms"][arm] = rec
    idx = next((i for i, r in enumerate(artifact["runs"]) if r["host"] == host), None)
    if idx is None:
        artifact["runs"].append(row)
    else:
        artifact["runs"][idx] = row
    fm.write_json(out, artifact)
    if host == "ci":
        fm.render(fm.read_json(fm.ARTIFACT) if os.path.exists(fm.ARTIFACT) else {"rungs": []},
                  fm.read_phases(), fm.README, write=True)
    payload = {"ok": not errors, "host": host, "artifact": os.path.relpath(out, HERE),
               "rendered": host == "ci",
               "bytes": {a: row["arms"][a]["exe_bytes"] for a in row["arms"]},
               "errors": errors}
    fm.emit(payload, args)
    return 0 if not errors else 2


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("run")
    p.add_argument("--merge", action="store_true")
    p.add_argument("--text", action="store_true")
    p.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)
    return cmd_run(args)


if __name__ == "__main__":
    sys.exit(main())
