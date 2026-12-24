//! A carried body that builds a closure crosses, and the closure's own body is
//! emitted by the dependent and runs.
//!
//! `quote 1.0.47` needs `Extend<TokenStream>` for `proc_macro2::TokenStream`,
//! whose body is `self.inner.extend(streams.into_iter().map(|stream| stream.inner))`:
//! a generic body that builds a closure. The closure is a body of its own — the
//! value carries the shim's address — so the side file carries it as a `closure`
//! record and a dependent emits the shim under its own symbol.
//!
//! Every case is a program: the dependent compiles against a dependency built the
//! way cargo builds one, runs, and is compared with the toolchain's rustc on its
//! bytes.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-closure-carry-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr], compiler: &PathBuf) -> (Option<i32>, String, String) {
    let output = Command::new(compiler).args(args).output().expect("the compiler runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A generic function that builds a closure and calls it, and a second one that
/// only builds one — both are `Rvalue::Closure` in a carried body.
const DEP: &str = "\
pub fn calls_a_closure<T>(_value: T) -> u64 {
    let bump = |n: u64| n + 9;
    bump(1)
}

pub fn builds_a_closure<T>(value: T) -> T {
    let bump = |n: u64| n + 9;
    let _kept = bump;
    value
}
";

fn dependency_of(dir: &PathBuf, source: &str) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run(
        &[
            "--crate-name".as_ref(),
            "dep".as_ref(),
            "--edition=2024".as_ref(),
            "--crate-type".as_ref(),
            "lib".as_ref(),
            "--emit=dep-info,metadata,link".as_ref(),
            "--out-dir".as_ref(),
            out.as_os_str(),
            dir.join("dep.rs").as_os_str(),
        ],
        &bustc(),
    );
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(
        &[
            "--crate-name".as_ref(),
            "app".as_ref(),
            "--edition=2024".as_ref(),
            "--out-dir".as_ref(),
            out.as_os_str(),
            "-o".as_ref(),
            binary.as_os_str(),
            "-L".as_ref(),
            format!("dependency={}", out.display()).as_ref(),
            "--extern".as_ref(),
            format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
            dir.join("app.rs").as_os_str(),
        ],
        &bustc(),
    );
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The side file names the closure record and the body's two closure operations.
#[test]
fn the_side_body_file_carries_a_closure() {
    let dir = scratch("side");
    let out = dependency_of(&dir, DEP);
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.starts_with("BUSTYBODY10\n"), "the file names the version that spells a closure: {text}");
    assert!(text.contains("body\tcalls_a_closure"), "the body is carried: {text}");
    assert!(text.contains("closure\tFn\t"), "the closure's own body is nested in the record: {text}");
    assert!(text.contains("closureval\t"), "the body builds the closure: {text}");
}

/// A program that calls a carried generic whose body calls a closure: the
/// dependent emits the shim under its own symbol and the call returns the number
/// rustc computes.
#[test]
fn a_program_runs_a_closure_in_a_carried_body() {
    let dir = scratch("calls");
    let out = dependency_of(&dir, DEP);
    let app = "fn main() {\n    println!(\"{}\", dep::calls_a_closure(3u64));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "10\n", "the closure's body ran and returned rustc's number");
}

/// A carried body that builds a closure without calling it still crosses: the
/// closure value is the value the function hands on.
#[test]
fn a_program_passes_through_a_carried_body_that_builds_a_closure() {
    let dir = scratch("builds");
    let out = dependency_of(&dir, DEP);
    let app = "fn main() {\n    println!(\"{}\", dep::builds_a_closure(7u64));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7\n", "the body carried the closure and returned its value");
}

/// The closure's bytes equal rustc's, so the shim the dependent emits computes
/// what rustc's closure computes.
#[test]
fn the_closure_program_matches_rustc() {
    let dir = scratch("rustc");
    let source = "fn main() {\n    println!(\"{}\", dep::calls_a_closure(3u64));\n}\n";
    let out = dependency_of(&dir, DEP);
    let (code, stdout, stderr) = program(&dir, &out, source);
    assert_eq!(code, Some(0), "bustc builds the program:\n{stderr}");
    let rustc_out = dir.join("rustc-out");
    std::fs::create_dir_all(&rustc_out).expect("a rustc directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run(
        &[
            "--crate-name".as_ref(),
            "dep".as_ref(),
            "--edition=2024".as_ref(),
            "--crate-type".as_ref(),
            "lib".as_ref(),
            "--out-dir".as_ref(),
            rustc_out.as_os_str(),
            dir.join("dep.rs").as_os_str(),
        ],
        &rustc(),
    );
    assert_eq!(code, Some(0), "rustc builds the dependency:\n{stderr}");
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app-rustc");
    let (code, _, stderr) = run(
        &[
            "--crate-name".as_ref(),
            "app".as_ref(),
            "--edition=2024".as_ref(),
            "-o".as_ref(),
            binary.as_os_str(),
            "-L".as_ref(),
            format!("dependency={}", rustc_out.display()).as_ref(),
            "--extern".as_ref(),
            format!("dep={}", rustc_out.join("libdep.rlib").display()).as_ref(),
            dir.join("app.rs").as_os_str(),
        ],
        &rustc(),
    );
    assert_eq!(code, Some(0), "rustc builds the program:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the rustc program runs");
    assert_eq!(stdout, String::from_utf8_lossy(&ran.stdout), "the two compilers print one answer");
}

/// A closure that **captures** a value is not this format's: its environment is a
/// struct this record does not carry, so the body is withheld by name and the
/// dependent is refused with that sentence rather than given half a closure.
#[test]
fn a_capturing_closure_is_withheld_by_name() {
    let dir = scratch("captures");
    let source = "\
pub fn capturing<T>(value: T) -> u64 {
    let k = 5u64;
    let add = |n: u64| n + k;
    add(1)
}
";
    let out = dependency_of(&dir, source);
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(
        image.lines().any(|line| line.starts_with("withheld-why\tcapturing\t")),
        "the body is withheld by name with its reason: {image}"
    );
    let reason = image
        .lines()
        .find(|line| line.starts_with("withheld-why\tcapturing\t"))
        .unwrap_or_default();
    assert!(reason.contains("a closure that captures"), "and the reason names the capture: {reason}");
    let (code, _, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::capturing(1u64));\n}\n");
    assert_ne!(code, Some(0), "a program calling it is refused, not handed half a closure");
    assert!(stderr.contains("carries no body for a dependency's generic item"), "with the generic sentence a withheld body gives: {stderr}");
}
