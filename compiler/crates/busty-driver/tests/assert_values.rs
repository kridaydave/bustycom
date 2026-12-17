//! A failed `assert_eq!` writes the two values it compared.
//!
//! rustc takes references to the operands and formats them through `Debug`, so a
//! failure writes three lines under the frame: the assertion, `  left: <Debug>`
//! and ` right: <Debug>`. This build wrote the first line alone, which left the
//! reader with a line number and a relation and no values — and a failing
//! `assert_eq!` is how almost every test reports its failure.
//!
//! Each case is one program, compiled and run by both compilers on both backends
//! and compared on stdout, on stderr with only the thread id masked, and on the
//! exit status. The shapes are the ones a test writes: an integer, a `&str`, a
//! `String`, an `Option`, a `Vec`, a struct with a derived `Debug`, `assert_ne!`,
//! a message the caller wrote, and two operands that are calls — the last one a
//! claim that each operand is evaluated once, because a second evaluation would
//! print the value the second call returned.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-assert-values-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ours")).expect("a scratch directory");
    std::fs::create_dir_all(dir.join("theirs")).expect("a scratch directory");
    dir
}

/// One compiler, one program, run from the directory the source sits in so a
/// panic names the file the same way under both compilers.
fn compile(program: &Path, compiler: &Path, name: &str, source: &str, llvm: bool) -> PathBuf {
    std::fs::write(program.join(format!("{name}.rs")), source).expect("the program is written out");
    let out = program.join("program");
    let mut command = Command::new(compiler);
    command.current_dir(program).arg("--edition").arg("2021").arg(format!("{name}.rs")).arg("-o").arg(&out);
    if llvm {
        command.env("BUSTY_BACKEND", "llvm");
    }
    let built = command.output().expect("the compiler runs");
    assert!(built.status.success(), "`{name}` compiles: {}", String::from_utf8_lossy(&built.stderr));
    out
}

fn run(binary: &Path) -> Output {
    Command::new(binary).output().expect("the program runs")
}

/// stderr with the thread id masked and nothing else: the id is the process's, so
/// no two runs of either compiler agree on it.
fn masked(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.strip_prefix("thread '") {
            Some(rest) => {
                out.push_str("thread '");
                out.push_str(&mask_thread_id(rest));
            }
            None => out.push_str(line),
        }
    }
    out
}

fn mask_thread_id(rest: &str) -> String {
    let Some((name, tail)) = rest.split_once("' (") else { return rest.to_owned() };
    let Some((id, after)) = tail.split_once(')') else { return rest.to_owned() };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return rest.to_owned();
    }
    format!("{name}' (<tid>){after}")
}

/// A program and the stderr rustc writes for it with the id masked. The literal is
/// pinned rather than only compared, so a change to the shape fails here even where
/// the two compilers would agree on something else.
struct Case {
    name: &'static str,
    source: &'static str,
    stderr: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "integers",
        source: "fn main() {\n    let a = 1;\n    let b = 2;\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at integers.rs:4:5:\n\
assertion `left == right` failed\n  left: 1\n right: 2\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "str_literal",
        source: "fn main() {\n    let a = \"hello\";\n    let b = \"world\";\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at str_literal.rs:4:5:\n\
assertion `left == right` failed\n  left: \"hello\"\n right: \"world\"\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "string",
        source: "fn main() {\n    let a = String::from(\"hello\");\n    let b = String::from(\"world\");\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at string.rs:4:5:\n\
assertion `left == right` failed\n  left: \"hello\"\n right: \"world\"\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "option",
        source: "fn main() {\n    let a: Option<i64> = Some(3);\n    let b: Option<i64> = None;\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at option.rs:4:5:\n\
assertion `left == right` failed\n  left: Some(3)\n right: None\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "vec",
        source: "fn main() {\n    let a = vec![1, 2, 3];\n    let b = vec![1, 2, 4];\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at vec.rs:4:5:\n\
assertion `left == right` failed\n  left: [1, 2, 3]\n right: [1, 2, 4]\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "derived_debug",
        source: "#[derive(Debug, PartialEq)]\nstruct Point { x: i32, y: i32 }\n\
fn main() {\n    let a = Point { x: 1, y: 2 };\n    let b = Point { x: 1, y: 3 };\n    assert_eq!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at derived_debug.rs:6:5:\n\
assertion `left == right` failed\n  left: Point { x: 1, y: 2 }\n right: Point { x: 1, y: 3 }\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    Case {
        name: "assert_ne",
        source: "fn main() {\n    let a = 1;\n    let b = 1;\n    assert_ne!(a, b);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at assert_ne.rs:4:5:\n\
assertion `left != right` failed\n  left: 1\n right: 1\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    // A message the caller wrote joins the assertion line after `: `, and the two
    // value lines follow it: rustc's message is not a replacement here, which is
    // what `assert!` does with one.
    Case {
        name: "message",
        source: "fn main() {\n    let code = 7u8;\n    assert_eq!(1 + 1, 3, \"bad {} of {{braces}}\", code);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at message.rs:3:5:\n\
assertion `left == right` failed: bad 7 of {braces}\n  left: 2\n right: 3\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
    // The operand is a call, and it counts its own calls: a value printed from a
    // second evaluation would be 2.
    Case {
        name: "evaluated_once",
        source: "static mut CALLS: i64 = 0;\nfn next() -> i64 {\n    unsafe {\n        CALLS += 1;\n        CALLS\n    }\n}\n\
fn main() {\n    assert_eq!(next(), 4);\n}\n",
        stderr: "\nthread 'main' (<tid>) panicked at evaluated_once.rs:9:5:\n\
assertion `left == right` failed\n  left: 1\n right: 4\n\
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    },
];

/// One case through both compilers, returned as (ours, theirs) for the status,
/// stdout and masked stderr.
fn pair(case: &Case, dir: &Path, llvm: bool) -> (Output, Output) {
    let ours = run(&compile(&dir.join("ours"), &bustc(), case.name, case.source, llvm));
    let theirs = run(&compile(&dir.join("theirs"), Path::new("rustc"), case.name, case.source, false));
    (ours, theirs)
}

/// The staging directory is named for the test that owns it as well as for the
/// process: two tests in one binary share a pid, so a name made of the pid and the
/// case alone is the same directory to both, and whichever starts second deletes the
/// first one's files mid-link (CI runs this target without `--test-threads=1`).
fn agrees_with_rustc(case: &Case, llvm: bool) {
    let dir = scratch(&format!("{}-{}", if llvm { "llvm" } else { "native" }, case.name));
    let (ours, theirs) = pair(case, &dir, llvm);
    let ours_stderr = masked(&ours.stderr);
    assert_eq!(ours_stderr, case.stderr, "`{}` writes rustc's stderr", case.name);
    assert_eq!(ours_stderr, masked(&theirs.stderr), "`{}` agrees with this toolchain's rustc", case.name);
    assert_eq!(ours.stdout, theirs.stdout, "`{}` writes rustc's stdout", case.name);
    assert_eq!(ours.status.code(), theirs.status.code(), "`{}` ends at rustc's status", case.name);
    assert_eq!(ours.status.code(), Some(101), "`{}` panics: {ours_stderr}", case.name);
}

#[test]
fn the_two_values_are_rustcs_on_the_native_encoder() {
    for case in CASES {
        agrees_with_rustc(case, false);
    }
}

#[test]
fn the_two_values_are_rustcs_on_the_llvm_text_arm() {
    let backend = Command::new(bustc())
        .args(["--print", "busty-backend"])
        .env("BUSTY_BACKEND", "llvm")
        .output()
        .expect("this compiler runs");
    let backend = String::from_utf8_lossy(&backend.stdout);
    assert!(
        backend.starts_with("llvm-text"),
        "`BUSTY_BACKEND=llvm` selected `{backend}`, so the cases below would not exercise the LLVM arm"
    );
    for case in CASES {
        agrees_with_rustc(case, true);
    }
}

/// `assert_eq!` borrows its operands, as rustc's does, so a program reads both of
/// them again afterwards — and the build that moved them would refuse this one.
#[test]
fn a_comparison_leaves_its_operands_readable() {
    let dir = scratch("native-readable");
    let source = "fn main() {\n    let a = String::from(\"hello\");\n    let b = String::from(\"world\");\n    \
assert_eq!(a, a);\n    assert_ne!(a, b);\n    println!(\"{} {}\", a, b);\n}\n";
    let ours = run(&compile(&dir.join("ours"), &bustc(), "readable", source, false));
    let theirs = run(&compile(&dir.join("theirs"), Path::new("rustc"), "readable", source, false));
    assert_eq!(String::from_utf8_lossy(&ours.stdout), "hello world\n", "{}", String::from_utf8_lossy(&ours.stderr));
    assert_eq!(ours.stdout, theirs.stdout, "rustc's stdout");
    assert_eq!(ours.status.code(), Some(0), "the checks pass: {}", String::from_utf8_lossy(&ours.stderr));
}
