#!/usr/bin/env python3
"""Drive `cargo` the way a user does, with `RUSTC` naming `bustc`.

This is the integration gate for the plumbing a real build needs, and it exists
because every one of these paths is a *cargo* invocation, not a compiler flag: the
compiler can accept `--extern` and still be unreachable if cargo is never handed
back the artifact it asked for.

Five scenarios, each a crate tree written to a scratch directory:

- `dependency`: a two-crate workspace. `dep` is a library with a public function,
  a public struct and a `&str` return; `app` calls all three. Cargo compiles `dep`
  with `--emit=metadata,link`, then hands `libdep*.rlib` to `app` as `--extern`.
- `transitive`: `app` -> `mid` -> `leaf`. Cargo hands a *library* target its
  dependency's `.rmeta`, not the archive, so this is the shape that says whether
  the link line follows the image's records.
- `build-script`: `build.rs` prints `cargo:rerun-if-changed`, `cargo:rustc-cfg`
  and `cargo:rustc-env`; the crate's `main` exists only behind the cfg and prints
  the env value, so a run that prints is a run where both were honoured.
- `out-dir`: `build.rs` reads `OUT_DIR` and prints the path back as a
  `cargo:rustc-env`; the check asserts the crate prints a directory that exists.
  The script matches on `env::var`'s `Result`, which is rustc's signature, but the
  path it prints is each compiler's own target directory, so the two runs have
  nothing to compare byte for byte: this scenario is bustc-only by construction.
- `tests`: `cargo test --lib` on a crate with three passing tests, one of them in
  a nested module.

The portable scenarios run a second time under the toolchain's own `rustc`, and
the outputs must match: "same as rustc" is the claim, so it is compared, not
asserted.

  ./scripts/cargo_plumbing.py             # run every scenario
  ./scripts/cargo_plumbing.py --json      # one JSON object on stdout
  ./scripts/cargo_plumbing.py --text      # human-readable lines
  ./scripts/cargo_plumbing.py --bustc /path/to/bustc --keep

Exit 0 when every scenario passes and every portable one matches rustc, 2 when a
scenario disagrees, 4 when `bustc` is missing (nothing was measured).
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


def run(command, env, cwd):
    completed = subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True)
    return completed.returncode, completed.stdout, completed.stderr


def cargo_env(bustc, target):
    env = dict(os.environ)
    env.update(
        {
            "CARGO_NET_OFFLINE": "true",
            "CARGO_TARGET_DIR": target,
            "CARGO_TERM_COLOR": "never",
        }
    )
    if bustc:
        env["RUSTC"] = bustc
        # A RUSTDOC that is not the toolchain's would be worse than none: cargo
        # runs doctests only when asked, and every scenario here asks for unit
        # tests, a build or a run.
        env.pop("RUSTDOC", None)
    else:
        env.pop("RUSTC", None)
        env.pop("RUSTDOC", None)
    return env


def package(name, files):
    for relative, text in files.items():
        write(os.path.join(name, relative), text)


def manifest(name, extra=""):
    return "[package]\nname = \"%s\"\nversion = \"0.1.0\"\nedition = \"2021\"\n%s" % (name, extra)


def scenario_dependency(work):
    write(
        os.path.join(work, "dep", "Cargo.toml"),
        manifest("dep"),
    )
    write(
        os.path.join(work, "dep", "src", "lib.rs"),
        "pub struct Point {\n    pub x: i64,\n    pub y: i64,\n}\n\n"
        "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n"
        "pub fn origin() -> Point {\n    Point { x: 3, y: 4 }\n}\n\n"
        "pub fn sum(p: Point) -> i64 {\n    p.x + p.y\n}\n\n"
        "pub fn greet() -> &'static str {\n    \"from dep\"\n}\n",
    )
    write(
        os.path.join(work, "app", "Cargo.toml"),
        manifest("app", "\n[dependencies]\ndep = { path = \"../dep\" }\n"),
    )
    write(
        os.path.join(work, "app", "src", "main.rs"),
        "fn main() {\n"
        "    println!(\"{}\", dep::add(2, 3));\n"
        "    let p = dep::origin();\n"
        "    println!(\"{}\", dep::sum(p));\n"
        "    println!(\"{}\", dep::greet());\n"
        "}\n",
    )
    return ["run", "--quiet", "--manifest-path", os.path.join("app", "Cargo.toml")]


def scenario_build_script(work):
    write(os.path.join(work, "Cargo.toml"), manifest("bs", "build = \"build.rs\"\n"))
    write(
        os.path.join(work, "build.rs"),
        "fn main() {\n"
        "    println!(\"cargo:rerun-if-changed=build.rs\");\n"
        "    println!(\"cargo:rustc-cfg=script_ran\");\n"
        "    println!(\"cargo:rustc-env=BUILD_TAG=from-script\");\n"
        "}\n",
    )
    write(
        os.path.join(work, "src", "main.rs"),
        "#[cfg(script_ran)]\nfn main() {\n    println!(\"{}\", env!(\"BUILD_TAG\"));\n}\n",
    )
    return ["run", "--quiet"]


def scenario_out_dir(work):
    write(os.path.join(work, "Cargo.toml"), manifest("od", "build = \"build.rs\"\n"))
    write(
        os.path.join(work, "build.rs"),
        "fn main() {\n"
        "    match std::env::var(\"OUT_DIR\") {\n"
        "        Ok(dir) => println!(\"cargo:rustc-env=OUT_DIR_SEEN={}\", dir),\n"
        "        Err(_) => println!(\"cargo:rustc-env=OUT_DIR_SEEN=missing\"),\n"
        "    }\n"
        "}\n",
    )
    write(
        os.path.join(work, "src", "main.rs"),
        "fn main() {\n    println!(\"{}\", env!(\"OUT_DIR_SEEN\"));\n}\n",
    )
    return ["run", "--quiet"]


def scenario_tests(work):
    write(os.path.join(work, "Cargo.toml"), manifest("tt"))
    write(
        os.path.join(work, "src", "lib.rs"),
        "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n"
        "pub fn twice(x: i64) -> i64 {\n    add(x, x)\n}\n\n"
        "#[cfg(test)]\nmod tests {\n"
        "    use crate::{add, twice};\n\n"
        "    #[test]\n    fn adds() {\n        assert_eq!(add(1, 2), 3);\n    }\n\n"
        "    #[test]\n    fn doubles() {\n        assert_eq!(twice(4), 8);\n    }\n\n"
        "    mod deeper {\n        #[test]\n        fn compares() {\n            assert!(1 < 2);\n        }\n    }\n}\n",
    )
    return ["test", "--lib", "--quiet"]


def scenario_transitive(work):
    write(os.path.join(work, "leaf", "Cargo.toml"), manifest("leaf"))
    write(os.path.join(work, "leaf", "src", "lib.rs"), "pub fn leaf() -> i64 {\n    11\n}\n")
    write(
        os.path.join(work, "mid", "Cargo.toml"),
        manifest("mid", "\n[dependencies]\nleaf = { path = \"../leaf\" }\n"),
    )
    write(os.path.join(work, "mid", "src", "lib.rs"), "pub fn mid() -> i64 {\n    leaf::leaf() + 1\n}\n")
    write(
        os.path.join(work, "app", "Cargo.toml"),
        manifest("app", "\n[dependencies]\nmid = { path = \"../mid\" }\n"),
    )
    write(
        os.path.join(work, "app", "src", "main.rs"),
        "fn main() {\n    println!(\"{}\", mid::mid());\n}\n",
    )
    return ["run", "--quiet", "--manifest-path", os.path.join("app", "Cargo.toml")]


SCENARIOS = [
    # name, builder, portable (comparable under rustc), expected marker in stdout
    ("dependency", scenario_dependency, True, "5\n7\nfrom dep\n"),
    # Cargo hands a *library* target its dependency's `.rmeta`, not the `.rlib`;
    # only a graph this deep shows whether the link line follows that shape.
    ("transitive", scenario_transitive, True, "12\n"),
    ("build-script", scenario_build_script, True, "from-script\n"),
    ("out-dir", scenario_out_dir, False, None),
    ("tests", scenario_tests, True, "test result: ok. 3 passed; 0 failed"),
]


def one(bustc, name, builder, portable, marker, keep_root):
    work = tempfile.mkdtemp(prefix="cargo-plumbing-%s-" % name, dir=keep_root)
    try:
        arguments = builder(work)
        target_bustc = os.path.join(work, "target-bustc")
        code, stdout, stderr = run(["cargo"] + arguments, cargo_env(bustc, target_bustc), work)
        result = {
            "name": name,
            "bustc_exit": code,
            "bustc_stdout": stdout,
            "bustc_stderr": stderr.strip().splitlines()[-1] if stderr.strip() else "",
            "ok": code == 0,
            "detail": "",
        }
        if code != 0:
            result["detail"] = "the cargo run failed; stderr's last line is above"
            return result
        if marker is not None:
            if name == "tests":
                result["ok"] = marker in stdout
            else:
                result["ok"] = stdout == marker
            if not result["ok"]:
                result["detail"] = "the program printed %r, expected %r" % (stdout, marker)
        else:
            # The OUT_DIR scenario's marker is the path itself: it must exist.
            printed = stdout.strip()
            result["ok"] = bool(printed) and os.path.isdir(printed)
            if not result["ok"]:
                result["detail"] = "the build script's OUT_DIR %r is not a directory" % printed
        if not result["ok"]:
            return result
        if portable:
            target_rustc = os.path.join(work, "target-rustc")
            code, stdout, stderr = run(["cargo"] + arguments, cargo_env(None, target_rustc), work)
            result["rustc_exit"] = code
            result["rustc_stdout"] = stdout
            if code != 0:
                result["ok"] = False
                result["detail"] = "the toolchain rustc run failed: %s" % (
                    stderr.strip().splitlines()[-1] if stderr.strip() else ""
                )
                return result
            if name == "tests":
                want = "test result: ok. 3 passed; 0 failed"
                result["ok"] = want in stdout
                if not result["ok"]:
                    result["detail"] = "rustc's own run did not report three passing tests"
            else:
                result["ok"] = stdout == marker
                if not result["ok"]:
                    result["detail"] = "rustc printed %r, bustc printed %r" % (stdout, marker)
        return result
    finally:
        if not keep_root:
            shutil.rmtree(work, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bustc", default=DEFAULT_BUSTC, help="the compiler binary to drive cargo with")
    parser.add_argument("--json", action="store_true", help="one JSON object on stdout")
    parser.add_argument("--text", action="store_true", help="human-readable lines")
    parser.add_argument("--keep", action="store_true", help="leave the scratch trees in place")
    parser.add_argument("--only", action="append", choices=[s[0] for s in SCENARIOS], help="run one scenario")
    arguments = parser.parse_args()

    if not os.path.isfile(arguments.bustc):
        print("no bustc at %s: build it with (cd compiler && cargo build -p busty-driver --bin bustc)" % arguments.bustc, file=sys.stderr)
        return 4
    keep_root = tempfile.mkdtemp(prefix="cargo-plumbing-keep-") if arguments.keep else None
    results = []
    try:
        for name, builder, portable, marker in SCENARIOS:
            if arguments.only and name not in arguments.only:
                continue
            results.append(one(arguments.bustc, name, builder, portable, marker, keep_root))
    finally:
        if keep_root:
            print("kept: %s" % keep_root, file=sys.stderr)

    ok = bool(results) and all(result["ok"] for result in results)
    payload = {
        "ok": ok,
        "bustc": arguments.bustc,
        "scenarios": [
            {key: value for key, value in result.items() if key.endswith("stderr") is False}
            for result in results
        ],
        "failed": [result["name"] for result in results if not result["ok"]],
    }
    if arguments.json:
        print(json.dumps(payload))
    elif arguments.text or not arguments.json:
        for result in results:
            print("%-12s %s %s" % (result["name"], "ok" if result["ok"] else "FAILED", result["detail"]))
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
