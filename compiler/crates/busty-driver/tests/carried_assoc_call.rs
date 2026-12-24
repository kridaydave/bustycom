//! A carried generic body that calls an **associated function** of a type —
//! `Tag::new()`, which has no receiver local — crosses and runs under the
//! dependent's own symbol.
//!
//! The encoder saw `Rvalue::Call { callee: Func(…) }` for an associated function
//! as a method call with a missing receiver and withheld the body with "a method
//! call whose receiver is not a value read out of a local". The record is
//! `assoccall`: the type it is named on, the method, its own type arguments and
//! its arguments.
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
    let dir = std::env::temp_dir().join(format!("bustc-assoc-call-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_on(args: &[&std::ffi::OsStr], backend: Option<&str>) -> (Option<i32>, String, String) {
    let mut command = Command::new(bustc());
    command.args(args);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let output = command.output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const DEP: &str = "\
pub struct Tag {
    pub n: u64,
}

impl Tag {
    pub fn new() -> Tag {
        Tag { n: 0 }
    }

    pub fn bump(&mut self, k: u64) {
        self.n = self.n + k;
    }

    pub fn value(&self) -> u64 {
        self.n
    }

    pub fn weighted(a: u64, b: u64) -> u64 {
        a * 10 + b
    }
}

pub fn made<T>(held: T) -> Tag {
    let _ = held;
    Tag::new()
}

pub fn weighted<T>(held: T, a: u64, b: u64) -> u64 {
    let _ = held;
    Tag::weighted(a, b)
}
";

fn dependency(dir: &PathBuf, backend: Option<&str>) -> PathBuf {
    let out = match backend {
        None => dir.join("out"),
        Some(name) => dir.join(format!("out-{name}")),
    };
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run_on(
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
        backend,
    );
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str, backend: Option<&str>) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run_on(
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
        backend,
    );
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

const APP: &str = "fn main() {\n    println!(\"{}\", dep::made(1u8).n);\n    println!(\"{}\", dep::weighted(2u8, 3, 4));\n}\n";

/// The acceptance: the associated-function call carries, the dependent compiles
/// it, and the program prints what rustc prints.
#[test]
fn an_associated_function_call_crosses() {
    let dir = scratch("cross");
    let out = dependency(&dir, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.contains("\nassoccall\t"), "the call is the record that names its type and name: {side}");
    assert!(!side.contains("withheld\tmade\t"), "the body is carried, not withheld: {side}");
    let (code, stdout, stderr) = program_on(&dir, &out, APP, None);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}

/// The same on the LLVM text arm. The text arm needs an assembler, and a host without
/// one says out loud that it did not run rather than passing in silence.
#[test]
fn the_llvm_text_arm_calls_it_to_the_same_bytes() {
    let dir = scratch("llvm");
    let out = dependency(&dir, Some("llvm"));
    let (code, stdout, stderr) = program_on(&dir, &out, APP, Some("llvm"));
    if code != Some(0) && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert_eq!(code, Some(0), "the LLVM text arm builds and runs the program:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}

/// This build writes the version that spells `assoccall`.
#[test]
fn the_side_file_is_the_current_body_version() {
    let dir = scratch("version");
    let out = dependency(&dir, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.starts_with("BUSTYBODY10\n"), "this build writes the version that spells `assoccall`: {side}");
}
