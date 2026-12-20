//! A `sealed` trait is **dispatchable and not nameable**: a dependent has to be able
//! to run the impl a bound promises, and must not be able to implement that trait.
//!
//! `zmij`'s `Buffer::format` is the shape this exists for: `fn format<F: Float>(&mut
//! self, f: F)` where `Float: private::Sealed` and `Sealed::is_nonfinite(self)` is the
//! method the body calls. The writer published no row for a trait in a private module,
//! so the dependent could name neither the trait nor the implementing symbol and the
//! body was withheld with "a bound call through a trait the image does not publish a
//! path for".
//!
//! What the image publishes now is the trait's **real module chain with every private
//! segment written `{name}`** — `{private}::Sealed`. Braces cannot appear in a Rust
//! identifier, so the identity is publishable and unnameable at once, and the three
//! guards below are the whole of why that is safe: the call runs, the trait cannot be
//! imported, and the trait cannot be implemented.
//!
//! One shape per file, because a refusal on line one hides every line after it.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-sealed-{}-{name}", std::process::id()));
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

/// A library whose public generic function calls a method of a trait declared in a
/// private module — `zmij::Buffer::format` in miniature.
const DEP: &str = "\
mod private {
    pub trait Sealed { fn s(&self) -> u8; }
}
pub trait Pub: private::Sealed {}
impl private::Sealed for u8 { fn s(&self) -> u8 { 3 } }
impl Pub for u8 {}
pub fn f<X: Pub>(x: X) -> u8 { x.s() }
";

fn dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), DEP).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2021".as_ref(),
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

fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2021".as_ref(),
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

/// The image files the trait under a path **no source can spell**, so a dependent can
/// dispatch through it and cannot write it: every private segment is `{name}`.
#[test]
fn the_image_files_a_private_traits_impl_under_an_unnameable_path() {
    let dir = scratch("image");
    let out = dependency(&dir);
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(
        image.lines().any(|line| line.starts_with("trait-impl\t{private}::Sealed\tu8")),
        "the impl is published, under the braced path: {image}"
    );
    assert!(
        image.lines().any(|line| line.contains("{private}::Sealed") && line.contains("\ts\t")),
        "and so is the method the bound promises: {image}"
    );
    assert!(
        !image.contains("\tprivate::Sealed\t") && !image.contains("\tdep::private::Sealed\t"),
        "and never under the module's real name, which is what keeps it unnameable: {image}"
    );
}

/// The acceptance: a dependent **runs** the method a private trait declares, at its
/// parameter's own instantiation, and prints what rustc prints for the same program.
#[test]
fn a_dependent_runs_a_method_a_private_trait_declares() {
    let dir = scratch("runs");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::f(7u8));\n}\n");
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "3\n", "which is what rustc prints for it");
}

/// The guard, half one: the trait cannot be **imported**. A `sealed` trait exists so a
/// downstream crate cannot implement it, and a fix that made it nameable would be
/// worse than the refusal it cleared.
#[test]
fn a_dependent_cannot_import_the_private_trait() {
    let dir = scratch("use");
    let out = dependency(&dir);
    let (code, _, stderr) = program(&dir, &out, "use dep::private::Sealed;\nfn main() { println!(\"{}\", 1u8.s()); }\n");
    assert_ne!(code, Some(0), "the import is refused: {stderr}");
    assert!(
        stderr.contains("dep::private") || stderr.contains("unresolved import"),
        "and the refusal names the path it could not reach: {stderr}"
    );
}

/// The guard, half two: the trait cannot be **implemented**. rustc's `E0603 module
/// `private` is private` and this build's `E0405 cannot find trait` are the same
/// refusal of the same program.
#[test]
fn a_dependent_cannot_implement_the_private_trait() {
    let dir = scratch("impl");
    let out = dependency(&dir);
    let (code, _, stderr) = program(
        &dir,
        &out,
        "struct Mine;\nimpl dep::private::Sealed for Mine { fn s(&self) -> u8 { 9 } }\nfn main() { println!(\"{}\", 1u8); }\n",
    );
    assert_ne!(code, Some(0), "the impl is refused: {stderr}");
    assert!(
        stderr.contains("cannot find trait") || stderr.contains("E0405") || stderr.contains("private"),
        "and the refusal is about the name, not about coherence: {stderr}"
    );
}

/// The guard, half three: the **published** identity is unspellable. `{` cannot begin
/// an identifier, so rustc's own lexer refuses the path the image files the impl under
/// — which is the property the whole design rests on.
#[test]
fn the_published_identity_is_not_something_a_program_can_write() {
    let dir = scratch("braced");
    let out = dependency(&dir);
    let (code, _, stderr) = program(
        &dir,
        &out,
        "struct Mine;\nimpl dep::{private}::Sealed for Mine { fn s(&self) -> u8 { 9 } }\nfn main() { println!(\"{}\", 1u8); }\n",
    );
    assert_ne!(code, Some(0), "the braced path is a syntax error: {stderr}");
    assert!(stderr.contains("expected identifier"), "on both compilers, at the brace: {stderr}");
}
