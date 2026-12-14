#!/usr/bin/env python3
"""Drive `cargo` the way a user does, with `RUSTC` naming `bustc`.

This is the integration gate for the plumbing a real build needs, and it exists
because every one of these paths is a *cargo* invocation, not a compiler flag: the
compiler can accept `--extern` and still be unreachable if cargo is never handed
back the artifact it asked for.

Six scenarios, each a crate tree written to a scratch directory:

- `dependency`: a two-crate workspace. `dep` is a library with a public function,
  a public struct and a `&str` return; `app` calls all three. Cargo compiles `dep`
  with `--emit=metadata,link`, then hands `libdep*.rlib` to `app` as `--extern`.
- `transitive`: `app` -> `mid` -> `leaf`. Cargo hands a *library* target its
  dependency's `.rmeta`, not the archive, so this is the shape that says whether
  the link line follows the image's records.
- `build-script`: `build.rs` prints `cargo:rerun-if-changed`, `cargo:rustc-cfg`
  and `cargo:rustc-env`. The crate has one `main` per side of the cfg: the cfg-on
  arm prints `cfg-on <env value>`, the cfg-off arm prints `cfg-off` and exits 3. So
  the output says *which* arm the compiler kept and what `env!` expanded to, and a
  `#[cfg]` that is ignored cannot pass either way — read as true it defines `main`
  twice and the build fails, read as false it prints the wrong line.
- `out-dir`: `build.rs` reads `OUT_DIR` and prints the path back as a
  `cargo:rustc-env`; the check asserts the crate prints a directory that exists.
  The script matches on `env::var`'s `Result`, which is rustc's signature, but the
  path it prints is each compiler's own target directory, so the two runs have
  nothing to compare byte for byte: this scenario is bustc-only by construction.
- `tests`: `cargo test --lib` on a crate with three tests, one in a nested module,
  each of which prints a mark carrying the value it asserts on. The scenario
  requires the three marks, the three `... ok` rows and the count — so a harness
  that reports tests it did not run, or a compiler that gets the arithmetic or the
  loop wrong, prints a different line and fails here.
- `doctests`: `cargo test` over a two-crate workspace, unit and doc tests both,
  with `RUSTC` and `RUSTDOC` naming the same `bustc`. The doc-test stage is
  rustdoc's, and rustdoc decodes a dependency's `.rmeta` with rustc's encoder,
  which this compiler does not write (`E0786`) — so `bustc` itself serves the
  stage, compiling and running each snippet with the compiler that built the crate.
  One clean run must report both of the crate's doc tests, one of them
  `compile_fail,E0308` — a stage that does not know the code word and drops the
  fence reports one, and fails here. `app`'s doc test calls `dep` across a crate
  boundary, the one shape that needs another crate's image and therefore the only
  fixture that can see the cross-crate path E0786 kills; a stage that compiled
  self-contained fences but not a snippet linking a dependency would fail on it.
  Four more runs each hold a property the stage may not lose: a fence with an
  unknown attribute is refused, not skipped, and the run exits non-zero; a snippet
  the compiler refuses is reported failed, never passed; a wrong example fails;
  and the invocations that are not doc tests — a
  documentation build, and a `--test` line with no source root — are refused
  loudly instead of answered with a verdict about nothing.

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
import re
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


def cargo_env(bustc, target, rustdoc=None):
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
        # Only the doc-test scenario names a RUSTDOC: it is the stage's, and the
        # rest ask for unit tests, a build or a run.
        if rustdoc:
            env["RUSTDOC"] = rustdoc
        else:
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
    # A module the dependent reaches *through*, and a type written in one and
    # re-exported at the root: the two shapes a real crate's surface is mostly
    # made of, and the two a metadata image has to carry by name rather than by
    # module.
    write(
        os.path.join(work, "dep", "src", "lib.rs"),
        "pub struct Point {\n    pub x: i64,\n    pub y: i64,\n}\n\n"
        "pub mod geo {\n    pub struct Pair {\n        pub a: i64,\n        pub b: i64,\n    }\n\n"
        "    pub fn make(a: i64, b: i64) -> Pair {\n        Pair { a, b }\n    }\n\n"
        "    pub fn span(p: Pair) -> i64 {\n        p.b - p.a\n    }\n}\n\n"
        "pub use geo::Pair;\n\n"
        "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n"
        "pub fn origin() -> Point {\n    Point { x: 3, y: 4 }\n}\n\n"
        "pub fn sum(p: Point) -> i64 {\n    p.x + p.y\n}\n\n"
        "pub fn greet() -> &'static str {\n    \"from dep\"\n}\n\n"
        # A type reached through its own name rather than a module's: an
        # associated function, and a method a `.` call reaches. Neither is a name
        # in any module's value namespace, so a surface that publishes modules
        # only cannot answer either.
        "impl Point {\n"
        "    pub fn at(x: i64, y: i64) -> Point {\n        Point { x, y }\n    }\n\n"
        "    pub fn norm1(&self) -> i64 {\n        self.x + self.y\n    }\n\n"
        "    pub fn flip(&mut self) -> i64 {\n        let t = self.x;\n        self.x = self.y;\n        self.y = t;\n        self.x\n    }\n\n"
        "    pub fn into_pair(self) -> Pair {\n        Pair { a: self.x, b: self.y }\n    }\n}\n\n"
        # An inherent method that declares type parameters of its own is left
        # out and said out loud: the image carries no generics.
        "pub struct Opaque {\n    seed: i64,\n}\n\n"
        "impl Opaque {\n    pub fn seed(&self) -> i64 {\n        self.seed\n    }\n}\n\n"
        # A **private** field whose type the image cannot name: `MaybeUninit<u8>`
        # is a shipped generic, and `ryu::Buffer` and `itoa::Buffer` are both
        # this shape. The struct must still cross — a dependent that only ever
        # calls `Slot::new()` needs its size, not its field's name — so the field
        # is carried as the layout it has. 24 bytes at align 1.
        "use core::mem::MaybeUninit;\n\n"
        "pub struct Slot {\n    bytes: [MaybeUninit<u8>; 24],\n}\n\n"
        "impl Slot {\n"
        "    pub fn new() -> Slot {\n        Slot { bytes: [MaybeUninit::uninit(); 24] }\n    }\n\n"
        "    pub fn stamp(&mut self, at: usize, value: u8) -> u8 {\n"
        "        self.bytes[at].write(value);\n"
        "        unsafe { self.bytes[at].assume_init() }\n    }\n}\n\n"
        # A **zero-sized** private field: the layout carried for it has to say
        # zero, not one. A `PhantomData`-shaped field is the commonest private
        # field a crate hands out, and a placeholder that costs a byte lays the
        # struct out one byte (or one alignment step) too wide — silently, since
        # the image is still honest. rustc: 4 bytes at align 4.
        "pub struct Tagged {\n    pub a: u32,\n    tag: [MaybeUninit<u8>; 0],\n}\n\n"
        # A **raw pointer** in a public signature, which is the first the image
        # carries. `ryu::raw::format64(f: f64, result: *mut u8) -> usize` is the
        # shape: a formatter a dependent can actually call, non-generic, writing
        # into the caller's own buffer. A pointer's representation is its own and
        # the pointee never crosses, so nothing is validated on the way out.
        "pub fn stamp(out: *mut u8, value: u8) -> u32 {\n"
        "    unsafe { *out = value; }\n    1\n}\n",
    )
    write(
        os.path.join(work, "app", "Cargo.toml"),
        manifest("app", "\n[dependencies]\ndep = { path = \"../dep\" }\n"),
    )
    write(
        os.path.join(work, "app", "src", "main.rs"),
        "use dep::Pair;\nuse dep::Point;\nuse std::mem::{align_of, size_of};\n\n"
        "fn main() {\n"
        "    println!(\"{}\", dep::add(2, 3));\n"
        "    let p = dep::origin();\n"
        "    println!(\"{}\", dep::sum(p));\n"
        "    println!(\"{}\", dep::greet());\n"
        "    let q: Pair = dep::geo::make(1, 4);\n"
        "    println!(\"{}\", dep::geo::span(q));\n"
        "    let r = Pair { a: 10, b: 20 };\n"
        "    println!(\"{} {}\", r.a, r.b);\n"
        "    let mut m = Point::at(6, 2);\n"
        "    println!(\"{}\", m.norm1());\n"
        "    println!(\"{}\", m.flip());\n"
        "    println!(\"{} {}\", m.x, m.y);\n"
        "    let q = m.into_pair();\n"
        "    println!(\"{} {}\", q.a, q.b);\n"
        "    println!(\"{}\", size_of::<Point>());\n"
        "    let mut slot = dep::Slot::new();\n"
        "    println!(\"{}\", size_of::<dep::Slot>());\n"
        "    println!(\"{}\", slot.stamp(7, 42));\n"
        "    println!(\"{} {}\", size_of::<dep::Tagged>(), align_of::<dep::Tagged>());\n"
        "    let mut buf = [0u8; 4];\n"
        "    let n = dep::stamp(buf.as_mut_ptr(), 7);\n"
        "    println!(\"{} {}\", n, buf[0]);\n"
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
    # Two `main`s, one per side of the cfg. The output says which one the
    # compiler kept, so a `#[cfg]` that is ignored cannot pass: read as true it
    # defines `main` twice and the build fails, read as false it runs the arm
    # that prints `cfg-off` and exits 3, where the build script's answer runs the
    # arm that prints `env!("BUILD_TAG")`. One string, two facts: the cfg came
    # from the build script's `cargo:rustc-cfg`, and the env from its
    # `cargo:rustc-env`.
    write(
        os.path.join(work, "src", "main.rs"),
        "#[cfg(script_ran)]\nfn main() {\n    println!(\"cfg-on {}\", env!(\"BUILD_TAG\"));\n}\n\n"
        "#[cfg(not(script_ran))]\nfn main() {\n"
        "    println!(\"cfg-off\");\n    std::process::exit(3);\n}\n",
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


TESTS_LIB = (
    "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n"
    "pub fn twice(x: i64) -> i64 {\n    add(x, x)\n}\n\n"
    "pub fn steps(n: i64) -> i64 {\n"
    "    let mut total = 0;\n"
    "    let mut i = 1;\n"
    "    while i <= n {\n        total = total + i;\n        i = i + 1;\n    }\n"
    "    total\n}\n\n"
    "#[cfg(test)]\nmod tests {\n"
    "    use crate::{add, twice};\n\n"
    "    #[test]\n    fn adds() {\n"
    "        println!(\"BUSTY-MARK adds {}\", add(-5, 8));\n"
    "        assert_eq!(add(-5, 8), 3);\n    }\n\n"
    "    #[test]\n    fn doubles() {\n"
    "        println!(\"BUSTY-MARK doubles {}\", twice(4));\n"
    "        assert_eq!(twice(4), 8);\n    }\n\n"
    "    mod deeper {\n"
    "        use crate::steps;\n\n"
    "        #[test]\n        fn sums() {\n"
    "            println!(\"BUSTY-MARK deeper {}\", steps(10));\n"
    "            assert_eq!(steps(10), 55);\n        }\n    }\n}\n"
)


def scenario_tests(work):
    write(os.path.join(work, "Cargo.toml"), manifest("tt"))
    write(os.path.join(work, "src", "lib.rs"), TESTS_LIB)
    # `--nocapture`: a passing test's output is what says the body ran and what it
    # computed. This compiler's harness ignores the flag because it never captures;
    # libtest needs it to print. No `--quiet`, because libtest then reports each
    # test by name, which is the same row shape this compiler's harness prints.
    return ["test", "--lib", "--", "--nocapture"]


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


# One fence per word rustdoc 1.99 accepts or rejects, all self-contained so the
# same file can be handed to the toolchain's rustdoc for the parity check. The
# tags are the ones a crate really writes: `compile_fail,E0308`,
# `should_panic(expected = "...")`, `playground`, an `ignore-<other target>`
# that must still run here, `test_harness`, `standalone_crate`, a typo rustdoc
# warns about and runs, and three fences rustdoc skips (`text`, `text,no_run`,
# `Rust`). The stage's job is to report what rustdoc reports for this file.
DOC_LIB = (
    "//! ```rust\n//! assert_eq!(2 + 2, 4);\n//! ```\n\n"
    "/// Plain fence, no language word.\n"
    "/// ```\n/// assert!(true);\n/// ```\n\n"
    "/// Must fail to compile, in rustdoc's documented code form.\n"
    "/// ```compile_fail,E0308\n/// let x: i64 = \"not an integer\";\n/// ```\n\n"
    "/// `expected` is accepted and not checked: this panics with another message,\n"
    "/// and its argument holds both separators, a comma and a space.\n"
    "/// ```should_panic(expected = \"boom, bang\")\n/// panic!(\"something else\");\n/// ```\n\n"
    "/// Compiles only.\n"
    "/// ```no_run\n/// let _url = \"https://example.invalid\";\n/// ```\n\n"
    "/// Reported, not run.\n"
    "/// ```ignore\n/// this is not rust at all\n/// ```\n\n"
    "/// Not Rust at all.\n"
    "/// ```text\n/// prose, not code\n/// ```\n\n"
    "/// A foreign language word in front of a Rust attribute: still not Rust.\n"
    "/// ```text,no_run\n/// assert!(true);\n/// ```\n\n"
    "/// A word rustdoc does not know, on a fence explicitly marked Rust: it warns,\n"
    "/// ignores the word, and runs the test.\n"
    "/// ```rust,not_an_attribute\n/// assert_eq!(1 + 1, 2);\n/// ```\n\n"
    "/// HTML-only words.\n"
    "/// ```rust,playground,noplayground\n/// assert!(true);\n/// ```\n\n"
    "/// Ignored on another target, so it runs on this one.\n"
    "/// ```rust,ignore-aarch64-apple-darwin\n/// assert_eq!(3 + 3, 6);\n/// ```\n\n"
    "/// Ignored here by rustdoc's containment rule.\n"
    "/// ```rust,ignore-linux\n/// assert!(false);\n/// ```\n\n"
    "/// A harness snippet: its own `#[test]` is what runs.\n"
    "/// ```rust,test_harness\n/// #[test]\n/// fn harnessed() {\n"
    "///     assert_eq!(6 * 7, 42);\n/// }\n/// ```\n\n"
    "/// Standalone crate: what every snippet here already is.\n"
    "/// ```rust,standalone_crate\n/// assert!(true);\n/// ```\n\n"
    "/// Capital R is a foreign language word to rustdoc.\n"
    "/// ```Rust\n/// assert!(true);\n/// ```\n\n"
    # Whitespace separates words as a comma does. A fixture with only
    # comma-separated tags cannot see a stage that drops the space form, and a
    # dropped Rust fence is the defect this stage exists to remove.
    # A block doc comment is a document too. A stage that reads only `///` collects
    # nothing here and answers `ok` over an empty set, which is the failure this
    # stage exists to remove rather than a pass.
    "/**\n"
    " * A block document, whose `*` gutter rustdoc strips.\n"
    " *\n"
    " * ```\n"
    " * assert_eq!(4 + 4, 8);\n"
    " * ```\n"
    " */\n"
    # `fn main` in a snippet's prose is not the snippet's entry point: rustdoc wraps
    # the statements in `main`, and a stage that skips the wrap puts them at item
    # level and reports rustdoc's passing snippet as a failure.
    "/// Prose that mentions `fn main` does not make the snippet its owner.\n"
    "/// ```\n"
    "/// // fn main would go here, but this snippet has none\n"
    "/// let s = \"fn main() {}\";\n"
    "/// assert!(!s.is_empty());\n"
    "/// ```\n\n"
    "/// Space-separated words are words to rustdoc.\n"
    "/// ```rust no_run\n/// let _path = \"https://example.invalid/space\";\n/// ```\n\n"
    "/// In the other order.\n"
    "/// ```no_run rust\n/// let _path = \"https://example.invalid/space-two\";\n/// ```\n\n"
    "/// A space-separated panic.\n"
    "/// ```rust should_panic\n/// panic!(\"spaced\");\n/// ```\n\n"
    "/// A space-separated compile failure.\n"
    "/// ```rust compile_fail\n/// let x: i64 = \"not an integer\";\n/// ```\n\n"
    "/// A space-separated ignore.\n"
    "/// ```rust ignore\n/// assert!(false);\n/// ```\n\n"
    # rustc permits inner attributes at the start of a function body, so a fence
    # that opens with one is a fence rustdoc runs. The wrapper this stage wraps it in
    # is that body, so the attribute has to be taken at block scope; a stage that
    # cannot parse it reports rustdoc's passing snippet as a failure.
    "/// An inner attribute at the start of the wrapper's block.\n"
    "/// ```\n/// #![allow(unused_variables)]\n/// let unread = 1;\n/// ```\n\n"

    "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n"
    "#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {\n"
    "        assert_eq!(super::add(1, 1), 2);\n    }\n}\n"
)

# The one fence the "unknown attribute" stages mutate: `rust,not_an_attribute`
# must be counted and run, so its body is the switch between pass and fail.
UNKNOWN_FENCE_BODY = '/// assert_eq!(1 + 1, 2);\n'
DOC_SUMMARY = re.compile(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored")
DOC_ROW = re.compile(r"^test \S+ - .* \.\.\. ", re.M)


def scenario_doctests(work):
    write(
        os.path.join(work, "Cargo.toml"),
        "[workspace]\nmembers = [\"dep\", \"app\"]\nresolver = \"2\"\n",
    )
    write(os.path.join(work, "dep", "Cargo.toml"), manifest("dep"))
    write(os.path.join(work, "dep", "src", "lib.rs"), DOC_LIB)
    write(
        os.path.join(work, "app", "Cargo.toml"),
        manifest("app", "\n[dependencies]\ndep = { path = \"../dep\" }\n"),
    )
    # The one fence that crosses a crate boundary. Every fence in DOC_LIB is
    # self-contained, so none of them needs a *dependency*'s metadata; this one
    # does, and that is the shape rustdoc's E0786 kills — a stage that dropped the
    # cross-crate path would still pass a fixture of self-contained fences.
    write(
        os.path.join(work, "app", "src", "lib.rs"),
        "/// A doc test whose snippet calls a dependency across a crate boundary.\n"
        "///\n"
        "/// ```\n/// assert_eq!(dep::add(2, 3), 5);\n/// ```\n"
        "pub fn use_dep() -> i64 {\n    dep::add(2, 3)\n}\n\n"
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn counted() {\n"
        "        assert_eq!(1 + 1, 2);\n    }\n}\n",
    )
    return ["test", "--quiet"]


def tests_ran(stdout):
    """Each of the three tests ran, printed what it asserts, and was counted.

    `--nocapture` is what makes this readable: libtest holds a passing test's
    output back, and this compiler's harness writes it out as it happens. So a
    `BUSTY-MARK` line is a test body that ran to its `println!`, and the number on
    it is the value that test asserts on — a compiler that gets `add`, `twice` or
    the loop in `steps` wrong prints a different mark even if it compiled the
    `assert_eq!` away. The three rows say the three names were registered and
    returned, and the summary is the count the crate asked for.
    """
    marks = sorted(re.findall(r"BUSTY-MARK [a-z]+ -?\d+", stdout))
    rows = re.findall(r"^test [A-Za-z_:]*(?:adds|doubles|sums) \.\.\.", stdout, re.M)
    return (
        marks == ["BUSTY-MARK adds 3", "BUSTY-MARK deeper 55", "BUSTY-MARK doubles 8"]
        and len(rows) == 3
        and "test result: ok. 3 passed; 0 failed" in stdout
    )


def doc_counts(text):
    """`(passed, failed, ignored, rows)` for one doc-test run, or `None`."""
    summary = DOC_SUMMARY.search(text)
    if not summary:
        return None
    return (int(summary.group(1)), int(summary.group(2)), int(summary.group(3)), len(DOC_ROW.findall(text)))


def doctest_ran(stdout, reference):
    """The doc stage's counts are the toolchain rustdoc's own, and the cross-crate
    fence ran.

    `--quiet` hides cargo's stage headers, so the result lines are the count: three
    stages of one test each (dep's unit test, app's unit test and app's doc test
    that calls `dep`) and the doc stage of `dep`, whose `(passed, failed, ignored)`
    must equal what rustdoc reports for the same file. A stage that drops a fence,
    or refuses one rustdoc runs, moves those numbers and fails. The `app` doc row
    is named directly: `dep`'s doc stage is self-contained, so only this row proves
    the stage compiled a snippet against another crate's image.
    """
    stages = DOC_SUMMARY.findall(stdout)
    return (
        len(stages) == 4
        and "app/src/lib.rs - use_dep" in stdout
        and sum(1 for stage in stages if tuple(int(part) for part in stage) == reference[:3]) == 1
        and sum(1 for stage in stages if stage[:3] == ("1", "0", "0")) == 3
    )


def doctest_stages(bustc, arguments, work, target):
    """The doc-test stage's properties, one run each. `(ok, detail)`."""
    dep_lib = os.path.join(work, "dep", "src", "lib.rs")

    def cargo_test(env):
        return run(["cargo"] + arguments, env, work)

    def without_bustc_runtime():
        env = dict(os.environ)
        for name in ("BUSTC", "RUSTC", "RUSTDOC"):
            env.pop(name, None)
        return env

    # The reference: the toolchain's rustdoc on the same file, which is the
    # verdict this stage has to reproduce. Nothing about it depends on bustc.
    code, reference_stdout, reference_stderr = run(
        ["rustdoc", "--test", "--edition", "2021", "dep/src/lib.rs"], without_bustc_runtime(), work
    )
    reference = doc_counts(reference_stdout)
    if code != 0 or reference is None:
        return False, "the reference rustdoc run failed: %s" % (reference_stderr.strip().splitlines()[-1:] or code)
    if reference[1]:
        return False, "the reference fixture has a failing doc test (%d failed)" % reference[1]

    code, stdout, _ = cargo_test(cargo_env(bustc, target, bustc))
    if code != 0:
        return False, "the doc-test run failed (cargo exit %d)" % code
    if not doctest_ran(stdout, reference):
        return False, "the doc-test stage did not report what rustdoc reports for the same file"

    # The same parity, taken directly: this compiler on the crate root against
    # rustdoc on the crate root. One refusal or one skip moves a number here, so a
    # word rustdoc accepts and this stage does not cannot slip through.
    code, stdout, stderr = run(
        [bustc, "--test", "--edition", "2021", "--test-run-directory", work, "dep/src/lib.rs"],
        without_bustc_runtime(),
        work,
    )
    if code != 0 or doc_counts(stdout) != reference:
        return False, "the stage reported %r where rustdoc reports %r" % (doc_counts(stdout), reference)

    # A word rustdoc does not know must not make a fence disappear: the fence runs,
    # so a false assertion inside it now fails the stage, as it does under rustdoc.
    write(dep_lib, DOC_LIB.replace(UNKNOWN_FENCE_BODY, "/// assert_eq!(1 + 1, 3);\n"))
    code, stdout, stderr = cargo_test(cargo_env(bustc, target, bustc))
    if code == 0 or "FAILED" not in stdout:
        return False, "a fence with an unknown attribute was skipped instead of run"

    # A snippet the compiler refuses is a failed test, never a passing one.
    write(dep_lib, DOC_LIB.replace("```compile_fail,E0308", "```"))
    code, stdout, stderr = cargo_test(cargo_env(bustc, target, bustc))
    if code == 0 or "FAILED" not in stdout:
        return False, "a snippet the compiler refused was reported as passed"

    # A doc test that cannot fail proves nothing: break the example, and the stage
    # must report it and cargo must exit non-zero.
    write(
        dep_lib,
        "//! ```\n//! assert_eq!(dep::add(2, 3), 6);\n//! ```\n\n"
        "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
    )
    code, stdout, stderr = cargo_test(cargo_env(bustc, target, bustc))
    if code == 0 or "FAILED" not in stdout:
        return False, "a wrong doc test passed anyway (cargo exit %d)" % code

    # Not a doc test at all. `cargo doc` renders HTML, which this compiler does not
    # do; a stage that compiled the crate and exited 0 instead would report a
    # documentation build that wrote no page.
    write(dep_lib, DOC_LIB)
    code, stdout, stderr = run(["cargo", "doc"], cargo_env(bustc, target, bustc), work)
    if code == 0 or not refuses(stdout, stderr, "does not render documentation"):
        return False, "a documentation build was not refused (cargo exit %d)" % code

    # A doc-test line with no crate root has nothing to read, so it reports no
    # verdict: exit 2 and no result line.
    code, stdout, stderr = run(
        [bustc, "--test", "--test-run-directory", work], without_bustc_runtime(), work
    )
    if code != 2 or "test result:" in stdout:
        return False, "a doc-test line without a source root reported a verdict (exit %d)" % code
    return True, ""


def refuses(stdout, stderr, marker):
    return marker in stdout or marker in stderr
SCENARIOS = [
    # name, builder, portable (comparable under rustc), expected marker in stdout
    ("dependency", scenario_dependency, True, "5\n7\nfrom dep\n3\n10 20\n8\n2\n2 6\n2 6\n16\n24\n42\n4 4\n1 7\n"),
    # Cargo hands a *library* target its dependency's `.rmeta`, not the `.rlib`;
    # only a graph this deep shows whether the link line follows that shape.
    ("transitive", scenario_transitive, True, "12\n"),
    # The marker is the cfg-on arm: the other arm prints `cfg-off` and exits 3, so
    # a `#[cfg]` that is ignored either breaks the build or prints the wrong line.
    ("build-script", scenario_build_script, True, "cfg-on from-script\n"),
    ("out-dir", scenario_out_dir, False, None),
    # Asserted by `tests_ran`, not by the summary line: three marks carrying the
    # values the tests assert, three `... ok` rows, and the count.
    ("tests", scenario_tests, True, None),
    # bustc-only by construction: this compiler's `.rmeta` is its own format, so
    # the doc-test stage is served by `bustc` in rustdoc's place rather than by the
    # toolchain's rustdoc, and there is no rustc run whose output it could match
    # character for character. The stage is checked by what it does instead — see
    # below.
    ("doctests", scenario_doctests, False, None),
]


def one(bustc, name, builder, portable, marker, keep_root):
    work = tempfile.mkdtemp(prefix="cargo-plumbing-%s-" % name, dir=keep_root)
    try:
        arguments = builder(work)
        target_bustc = os.path.join(work, "target-bustc")
        # `cargo` would otherwise hand doc tests to the toolchain's `rustdoc`,
        # which cannot read this compiler's `.rmeta`: the compiler serves them.
        rustdoc = bustc if name == "doctests" else None
        code, stdout, stderr = run(["cargo"] + arguments, cargo_env(bustc, target_bustc, rustdoc), work)
        result = {
            "name": name,
            "bustc_exit": code,
            "bustc_stdout": stdout,
            "bustc_stderr": stderr.strip().splitlines()[-1] if stderr.strip() else "",
            "ok": code == 0,
            "detail": "",
        }
        if code != 0:
            failed = [line for line in stdout.splitlines() if line.endswith(" ... FAILED")]
            if name == "doctests" and failed:
                result["detail"] = "the doc-test stage failed: %s" % "; ".join(failed[:3])
            else:
                result["detail"] = "the cargo run failed; stderr's last line is above"
            return result
        if name == "doctests":
            result["ok"], result["detail"] = doctest_stages(bustc, arguments, work, target_bustc)
            return result
        if name == "tests":
            result["ok"] = tests_ran(stdout)
            if not result["ok"]:
                result["detail"] = "the tests did not print their marks and count three: %r" % stdout
        elif marker is not None:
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
                result["ok"] = tests_ran(stdout)
                if not result["ok"]:
                    result["detail"] = "rustc's own run did not print the three marks and count three"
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
