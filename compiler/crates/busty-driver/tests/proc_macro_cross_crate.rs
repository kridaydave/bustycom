//! A dependency's signature may name a type of the **`proc-macro` crate**.
//!
//! `proc_macro2`'s `Span::unstable` returns `proc_macro::Span`, so the image spells
//! that path — and the dependent could not name it: `quote` was refused with
//! `the metadata of proc_macro2 gives Span::unstable a signature this build cannot
//! represent: proc_macro::Span`. The `proc-macro` crate is shipped rather than part
//! of the floor, and its surface is spliced into a crate only when that crate's own
//! text names it, under a hidden module name; the `extern crate proc_macro;`
//! binding that makes the written spelling resolve is made *after* the images are
//! read. So the reader reaches the type by the name the splice gave it.
//!
//! Two directions, and both matter: a dependent that names `proc_macro::Span`
//! compiles and agrees with rustc, and a signature of a shape the image can never
//! spell is still refused **by name** rather than dropped in silence.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-proc-macro-{}-{name}", std::process::id()));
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

/// The dependency `proc_macro2` is: it names `proc_macro` itself, and one of its
/// public functions returns a `proc_macro` type.
const DEP: &str = r#"
extern crate proc_macro;

pub struct Span;

impl Span {
    pub fn unstable(self) -> proc_macro::Span {
        proc_macro::Span::call_site()
    }
}
"#;

/// The dependent that names the type: `extern crate proc_macro;` puts the surface
/// in scope for the signature it writes, and the call it makes returns the
/// dependency's payload rather than a `proc_macro::Span` (which panics outside a
/// proc-macro build under both compilers).
#[test]
fn a_dependent_that_names_proc_macro_span_compiles() {
    let user = r#"
extern crate proc_macro;

use dep::Span;

fn main() {
    let f: fn(Span) -> proc_macro::Span = Span::unstable;
    println!("{}", (f as usize) != 0);
}
"#;
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir, DEP);
        assert!(ok, "the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, user);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "`{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let theirs = build(&rustc(), &scratch("span-rustc"));
    let dir = scratch("span");
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
}

/// The other direction: a signature the image can never spell is refused by
/// **name**, so a reader is told what stopped it instead of being handed a call
/// that does not exist.
#[test]
fn a_signature_the_image_cannot_spell_is_refused_by_name() {
    let dir = scratch("unspellable");
    let (ok, stderr) = build_dep(
        &bustc(),
        &dir,
        r#"
pub fn render(v: &dyn std::fmt::Debug) -> usize {
    let _ = v;
    4
}
"#,
    );
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
fn main() {
    println!("{}", dep::render(&1));
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a program rustc refuses compiled");
    assert!(
        stderr.contains("render") && stderr.contains("no spelling"),
        "the refusal names the item and the shape:\n{stderr}"
    );
}
