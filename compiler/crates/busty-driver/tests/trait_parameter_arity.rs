//! A dependency's trait declares its parameters, and a dependent writing them is
//! held to rustc's arity.
//!
//! The metadata image carried a foreign trait's method names and associated types
//! and **not its parameters**, so every foreign trait read as taking none:
//! `impl<'de> de::IntoDeserializer<'de, Error> for Map<String, Value>` was
//! `E0107 trait takes 0 generic arguments but 1 generic argument was supplied`.
//! serde_json writes four such impls, and the declaration behind them is
//! `trait IntoDeserializer<'de, E = Error>` — two positions, one of them
//! defaulted, which is also what says a use may write one argument.
//!
//! These tests are the three states a parameter's entry has to carry: a lifetime
//! with no default, a type argument written after it, and the default used by
//! writing one argument. Each builds the dependency and the dependent with the
//! same compiler, and the two compilers' programs are compared byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-trait-params-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The dependency: one trait taking a lifetime and a type with a default, one
/// public error type for the default to name, and one function that returns it.
const DEP: &str = r#"
pub struct Error;

pub trait Into<'de, E = Error> {
    fn go(self) -> u64;
}

pub fn forever<'de>() -> &'de str {
    "many"
}
"#;

/// Build `src` as the library `dep` into `dir`, answering this compiler's stderr.
fn build_dep(compiler: &Path, dir: &Path, src: &str) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Build `src` as a binary against `libdep.rlib` in `dir`.
fn build_user(compiler: &Path, dir: &Path, src: &str, name: &str) -> std::process::Output {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, src).expect("the program");
    Command::new(compiler)
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(dir)
        .arg("-o")
        .arg(dir.join(name))
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// The dependent's stdout and exit code under both compilers, which must agree.
fn agrees_with_rustc(dep: &str, user: &str, name: &str) {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir, dep);
        assert!(ok, "{name}: the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, user, "probe");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{name}: `{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let theirs = build(&rustc(), &scratch(&format!("{name}-rustc")));
    let dir = scratch(name);
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "{name}: this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "{name}: exit codes differ");
}

/// The impl serde_json writes: the trait's two parameters written out, the
/// lifetime first and the error type second.
#[test]
fn a_foreign_traits_two_parameters_are_written() {
    agrees_with_rustc(
        DEP,
        r#"
use dep::Into;

struct S;

impl<'de> dep::Into<'de, dep::Error> for S {
    fn go(self) -> u64 {
        41
    }
}

fn main() {
    println!("{}", S.go() + 1);
}
"#,
        "both-arguments",
    );
}

/// The default is the type a use that omits the second argument gets, and the
/// arity rule has to know which positions are optional.
#[test]
fn a_defaulted_parameter_may_be_left_out() {
    agrees_with_rustc(
        DEP,
        r#"
use dep::Into;

struct S;

impl<'de> dep::Into<'de> for S {
    fn go(self) -> u64 {
        7
    }
}

fn main() {
    println!("{}", S.go() * 6);
}
"#,
        "default-used",
    );
}

/// One argument too many is the refusal rustc makes, with the count the
/// declaration actually declares.
#[test]
fn one_argument_too_many_is_refused() {
    let dir = scratch("too-many");
    let (ok, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
struct S;

impl<'de> dep::Into<'de, dep::Error, dep::Error> for S {
    fn go(self) -> u64 {
        0
    }
}

fn main() {
    println!("{}", S.go());
}
"#,
        "probe",
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a program rustc refuses compiled");
    assert!(
        stderr.contains("E0107") && stderr.contains("generic argument"),
        "the arity refusal is rustc's own code:\n{stderr}"
    );
}
