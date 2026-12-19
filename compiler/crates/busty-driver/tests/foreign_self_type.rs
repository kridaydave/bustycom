//! A carried `impl` whose self type is a type the compiler **ships**.
//!
//! `quote` 1.0.47 writes `impl ToTokens for CStr` and `impl ToTokens for CString`,
//! and both rows reached a dependent's reader and were withheld: the record's self
//! type is a token — `str`, a primitive's name, `String`, `bool`, `char`, or a path
//! the image's `struct` records carry — and `core::ffi::CStr` is none of those. The
//! path names a type the dependent's own floor declares, so the row is spelled and
//! resolvable; what refused it was the reader's rule for a path rooted in a module
//! with a `mod` item behind it, which the spliced `core` and `std` roots always have.
//!
//! The second arm is the dependent that writes none of those words — `quote`'s own
//! dependents are `fn main() {}` in the smallest case. Its text demanded no `ffi`
//! fragment, so the type the record names was not in its tree at all and the row was
//! withheld *and* warned about, for a type the dependent could have named. The
//! images a crate reads demand the surface modules their paths name, so a dependent
//! of a crate whose records say `std::ffi::CString` keeps `std::ffi` and carries the
//! row without a warning.
//!
//! Each test builds its own two-crate tree in a directory named for the test.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-foreign-self-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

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

/// The impl rows the writer must carry: a `trait-impl` and the `trait-method` that
/// hangs off it, both under the path the dependent can spell.
const DEP: &str = r#"
use core::ffi::CStr;
use std::ffi::CString;

pub trait ItsTrait {
    fn to_something(&self) -> usize;
}

impl ItsTrait for CStr {
    fn to_something(&self) -> usize { self.to_bytes().len() }
}

impl ItsTrait for CString {
    fn to_something(&self) -> usize { self.as_bytes().len() }
}

pub fn make() -> CString { CString::new("xy").unwrap() }
"#;

/// The sentences the reader used to print for these two rows.
const OLD_CSTR: &str =
    "`dep` exports `core::ffi::CStr::to_something`, whose signature names `core::ffi::CStr`";
const OLD_CSTRING: &str =
    "`dep` exports `std::ffi::CString::to_something`, whose signature names `std::ffi::CString`";

/// A dependent that writes the type's name and calls through the impl: stdout,
/// exit code and the absence of a withheld warning all have to hold.
#[test]
fn an_impl_for_a_shipped_cstr_is_called_by_a_dependent_that_names_it() {
    let user = r#"
use core::ffi::CStr;
use dep::ItsTrait;

fn main() {
    let c = dep::make();
    let s: &CStr = &c;
    println!("cstr {}", s.to_something());
    println!("cstring {}", c.to_something());
}
"#;
    let dir = scratch("names-it");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(built, "the dependency did not build:\n{stderr}");
    // The writer carries both rows, spelled by the path the reader resolves.
    let image = std::fs::read_to_string(dir.join("libdep.rmeta")).expect("the image beside the rlib");
    assert!(
        image.contains("trait-impl\tItsTrait\tcore::ffi::CStr"),
        "the image does not carry the `CStr` impl row:\n{image}"
    );
    assert!(
        image.contains("trait-method\t0\tItsTrait\tcore::ffi::CStr\tto_something"),
        "the image does not carry the `CStr` method row:\n{image}"
    );
    let out = build_user(&bustc(), &dir, user);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "this build refused the dependent:\n{stderr}");
    assert!(!stderr.contains(OLD_CSTR), "the `CStr` row is still withheld:\n{stderr}");
    assert!(!stderr.contains(OLD_CSTRING), "the `CString` row is still withheld:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    let ours = (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code());
    let _ = std::fs::remove_dir_all(&dir);

    let dir = scratch("names-it-rustc");
    let (built, stderr) = build_dep(&rustc(), &dir, DEP);
    assert!(built, "rustc refused the dependency:\n{stderr}");
    let out = build_user(&rustc(), &dir, user);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "rustc refused the dependent:\n{stderr}");
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    let theirs = (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code());
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
}

/// The dependent whose own text names nothing: the rows are still resolvable, and
/// a program that never mentions them compiles without a warning about them.
#[test]
fn a_dependent_that_names_none_of_it_gets_no_warning_for_the_row() {
    let dir = scratch("names-nothing");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP);
    assert!(built, "the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, "fn main() { println!(\"quiet\"); }\n");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "this build refused the dependent:\n{stderr}");
    assert!(!stderr.contains(OLD_CSTR), "the `CStr` row is still withheld:\n{stderr}");
    assert!(!stderr.contains(OLD_CSTRING), "the `CString` row is still withheld:\n{stderr}");
}
