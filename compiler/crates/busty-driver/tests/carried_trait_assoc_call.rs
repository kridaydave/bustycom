//! A carried generic body calls a trait's **associated function** — a method with no
//! receiver — and a body that builds a vector (the iterator's materialised buffer)
//! crosses with it.
//!
//! The two records are what a `.collect()` into a `FromIterator` collection needs:
//! the collection is built in a vector and handed to `from_iter`, which is a trait
//! associated function and so has no receiver to fold into a `bound` call. Every case
//! is a program: the dependency compiles, the dependent compiles against it, runs,
//! and prints what the toolchain's rustc prints.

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
    let dir = std::env::temp_dir().join(format!("bustc-assoc-call-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const DEP: &str = "\
pub trait Mark {
    fn mark(x: u64) -> u64;
}

pub struct Marker;

impl Mark for Marker {
    fn mark(x: u64) -> u64 { x + 1 }
}

pub fn through<T>(seed: T, x: u64) -> u64 {
    let _ = seed;
    Marker::mark(x)
}

pub fn build<T>(seed: T) -> Vec<u64> {
    let _ = seed;
    let mut v: Vec<u64> = Vec::new();
    v.push(10u64);
    v.push(20u64);
    v.push(30u64);
    v
}
";

fn dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(&[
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
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

fn rustc_program(dir: &PathBuf, source: &str) -> String {
    let out = dir.join("rustc-out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the dependency builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the program builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

const APP: &str = "fn main() {\n    println!(\"{}\", dep::through(0u8, 41));\n}\n";

#[test]
fn an_associated_trait_function_and_a_built_vector_cross() {
    let dir = scratch("cross");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.contains("\ntraitassoc\t"), "the associated call is the record that carries it: {side}");
    assert!(side.contains("\nbody\tbuild\t"), "the vector-building body crosses as its own body: {side}");
    assert!(side.contains("\nvecnew\t"), "the vector the body builds crosses as its own record: {side}");
    assert!(side.contains("\npush\t"), "and each pushed item with it: {side}");
    let (code, stdout, stderr) = program_on(&dir, &out, APP);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}
