//! A carried body that matches on an enum value crosses: the match lowers to a
//! discriminant read (`Rvalue::Discriminant`) and a switch, and the dependent
//! instantiates it at the caller's type.
//!
//! `quote`'s `proc_macro2` bodies are the instance: a generic body that tests the
//! tag of an enum it was handed.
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
    let dir = std::env::temp_dir().join(format!("bustc-match-carry-{}-{name}-{nanos}", std::process::id()));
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

/// A generic function that matches an enum value it was handed, and a second that
/// matches a reference to one.
const DEP: &str = "\
pub enum Shape {
    Point,
    Line,
    Area,
}

pub fn describe<T>(shape: Shape, _value: T) -> u64 {
    match shape {
        Shape::Point => 1u64,
        Shape::Line => 2u64,
        Shape::Area => 3u64,
    }
}

pub fn describe_ref<T>(shape: &Shape, _value: T) -> u64 {
    match shape {
        Shape::Point => 10u64,
        Shape::Line => 20u64,
        Shape::Area => 30u64,
    }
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

/// The side file carries the match's discriminant read rather than withholding the
/// body by name.
#[test]
fn the_side_body_file_carries_a_discriminant_read() {
    let dir = scratch("side");
    let out = dependency_of(&dir, DEP);
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.lines().any(|line| line.starts_with("body\tdescribe\t")), "the body crossed: {text}");
    assert!(
        !text.lines().any(|line| line.starts_with("withheld\tdescribe\t")),
        "and is not withheld for the discriminant: {text}"
    );
    assert!(text.lines().any(|line| line.starts_with("disc\t")), "the discriminant is a record of its own: {text}");
}

/// A program that calls the carried generic: the dependent reads the tag and
/// switches on it, printing rustc's answer.
#[test]
fn a_program_matches_a_carried_enum_value() {
    let dir = scratch("runs");
    let out = dependency_of(&dir, DEP);
    let app = "fn main() {\n    println!(\"{}\", dep::describe(dep::Shape::Line, 0u8));\n    println!(\"{}\", dep::describe(dep::Shape::Area, 0u8));\n    println!(\"{}\", dep::describe(dep::Shape::Point, 0u8));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "2\n3\n1\n", "the match ran and returned rustc's numbers");
}

/// A match through a reference to the enum is the same discriminant read with one
/// dereference in the place.
#[test]
fn a_program_matches_a_carried_enum_reference() {
    let dir = scratch("ref");
    let out = dependency_of(&dir, DEP);
    let app = "fn main() {\n    let shape = dep::Shape::Area;\n    println!(\"{}\", dep::describe_ref(&shape, 0u8));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "30\n", "the match through the reference returned rustc's number");
}

/// The program's bytes equal rustc's, so the instantiated body computes what
/// rustc's body computes.
#[test]
fn the_enum_match_program_matches_rustc() {
    let dir = scratch("rustc");
    let source = "fn main() {\n    println!(\"{}\", dep::describe(dep::Shape::Line, 0u8));\n    println!(\"{}\", dep::describe(dep::Shape::Area, 0u8));\n    println!(\"{}\", dep::describe(dep::Shape::Point, 0u8));\n}\n";
    let out = dependency_of(&dir, DEP);
    let (code, stdout, stderr) = program(&dir, &out, source);
    assert_eq!(code, Some(0), "bustc builds the program:\n{stderr}");
    let rustc_out = dir.join("rustc-out");
    std::fs::create_dir_all(&rustc_out).expect("a rustc directory");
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
