//! A dependency's generic method over `impl FnMut(..) -> Result<..>` that calls
//! through its callable parameter and propagates an aliased `Result` with `?`.
//!
//! `syn`'s `Attribute::parse_nested_meta` is the shape: it forwards its `logic`
//! closure to a private generic helper, which calls `logic(...)?` where `?` is on
//! the crate's own `Result<T>` alias. The body was withheld for two reasons —
//! the alias never expanded for the call bound's return or the enclosing return
//! type, and MIR lowering had no callee for a callable parameter — so a
//! dependent's `attr.parse_nested_meta(|meta| ...)` could not instantiate it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-callable-alias-{}-{name}", std::process::id()));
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

const DEP: &str = r#"
pub struct Error;
pub type Result<T> = core::result::Result<T, Error>;

pub struct Meta {
    pub path: u32,
}

pub struct Attribute;

fn parse_nested_meta(input: u32, mut logic: impl FnMut(Meta) -> Result<()>) -> Result<()> {
    logic(Meta { path: input })?;
    Ok(())
}

impl Attribute {
    pub fn parse_nested_meta(&self, logic: impl FnMut(Meta) -> Result<()>) -> Result<()> {
        parse_nested_meta(7, logic)
    }
}
"#;

const USER: &str = r#"
fn main() {
    let attr = dep::Attribute;
    let result = attr.parse_nested_meta(|meta| {
        println!("path={}", meta.path);
        Ok(())
    });
    let _ = result;
    println!("done");
}
"#;

#[test]
fn a_callable_parameter_and_aliased_result_cross_as_a_carried_body() {
    let build = |compiler: &Path, dir: &Path| {
        let (built, stderr) = build_dep(compiler, dir, DEP);
        assert!(built, "the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, USER);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "`{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let dir = scratch("rustc");
    let theirs = build(&rustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = scratch("bustc");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(built, "the dependency did not build:\n{stderr}");
    let body = std::fs::read_to_string(dir.join("libdep.bmeta")).expect("the side body file");
    assert!(body.contains("body\t{parse_nested_meta}\t"), "the private helper's body is carried:\n{body}");
    assert!(body.contains("body\tAttribute::parse_nested_meta#"), "the method's body is carried:\n{body}");
    let out = build_user(&bustc(), &dir, USER);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "this build refused the dependent:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    let ours = (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
    assert_eq!(ours.0, "path=7\ndone\n");
}
