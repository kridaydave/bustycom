//! `s.parse()` where the place the result goes names no type.
//!
//! `#1361` made `s.parse::<T>()` reach a dependency's `FromStr` impl, and its
//! test wrote the turbofish — the spelling the implementer writes. The spelling
//! a caller writes is the inferred one, `let n: Num = s.parse().unwrap()`, where
//! the type is on the *accessor* and reaches `parse` only after `unwrap` has
//! handed the payload back. There the payload was an integer variable, so `Num`
//! unified with it and the compiler answered `E0308 expected Num, found i32`
//! where rustc runs the program.
//!
//! The payload is an open argument now and the decision is taken once the body's
//! inference has settled: an integer keeps the width path, a float keeps the
//! prelude's decimal routine, and anything else is the target's own `FromStr`
//! impl. These tests write both spellings and compare the two compilers' bytes;
//! the last one pins the refusal's sentence, because a target with no `FromStr`
//! must read rustc's `E0277` rather than the integer parse's `E0308`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

/// A scratch directory named for the test, so two runs of it agree about where
/// to look and no run reads another's dependency.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-from-str-inferred-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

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

fn build_user(compiler: &Path, dir: &Path, src: &str) -> std::process::Output {
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    Command::new(compiler)
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// The dependent's stdout and exit code under both compilers, which must agree.
fn agrees_with_rustc(dep: &str, user: &str, name: &str) {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir, dep);
        assert!(ok, "{name}: the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, user);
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

const NUM: &str = r#"
use core::result::Result;
use core::str::FromStr;

#[derive(Debug, Clone, Copy)]
pub struct Bad;

pub struct Num(pub u32);

impl FromStr for Num {
    type Err = Bad;

    fn from_str(s: &str) -> Result<Num, Bad> {
        Result::Ok(Num(s.len() as u32))
    }
}
"#;

/// Both spellings of one impl: the turbofish `#1361` made work, and the inferred
/// form a caller writes when the binding already names the type.
#[test]
fn the_inferred_form_parses_through_a_dependencys_from_str() {
    agrees_with_rustc(
        NUM,
        r#"
fn main() {
    let written = "42".parse::<dep::Num>().unwrap();
    let inferred: dep::Num = "42".parse().unwrap();
    let fallback: dep::Num = "abcd".parse().unwrap_or(dep::Num(0));
    println!("{} {} {}", written.0, inferred.0, fallback.0);
}
"#,
        "num",
    );
}

/// An integer target keeps the width path, whichever spelling names it, and a
/// float keeps the prelude's own decimal routine: the open payload must decide
/// to these and not to the `FromStr` lookup.
#[test]
fn an_integer_and_a_float_target_keep_their_own_parse() {
    agrees_with_rustc(
        NUM,
        r#"
fn main() {
    let small: u8 = "200".parse().unwrap();
    let wide = "123456".parse::<i64>().unwrap();
    let rounded: f64 = "1.5".parse().unwrap();
    println!("{} {} {}", small, wide, rounded);
}
"#,
        "scalars",
    );
}

/// A target with no `FromStr` impl is rustc's `E0277`, and not the integer
/// parse's `E0308`: the payload settled on a type and there is nothing that
/// turns text into it.
#[test]
fn a_target_with_no_from_str_is_e0277_and_not_the_integer_parse() {
    let dep = r#"
pub struct Plain(pub u8);
"#;
    let user = r#"
fn main() {
    let plain: dep::Plain = "7".parse().unwrap();
    println!("{}", plain.0);
}
"#;
    let dir = scratch("no-impl");
    let (ok, stderr) = build_dep(&bustc(), &dir, dep);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, user);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a target with no `FromStr` was accepted:\n{stderr}");
    assert!(
        stderr.contains("the trait bound `Plain: FromStr` is not satisfied"),
        "the refusal does not name the missing impl:\n{stderr}"
    );
    assert!(
        !stderr.contains("found `i32`"),
        "the refusal is the integer parse's mismatched types, not a missing impl:\n{stderr}"
    );
}
