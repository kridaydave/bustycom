//! A dependency's generic **function** is carried by name and by parameter, and a
//! dependent that calls it is refused in that language rather than in a type
//! error's.
//!
//! The image wrote a `fn` record for `pub fn ident<T>(v: T) -> T` — the symbol, the
//! signature `param:0 -> param:0`, and not one word about the declaration's
//! parameters. Two wrong answers followed, and both read as statements about the
//! program the user wrote:
//!
//! - `dep::ident(3u32)` — the argument met the callee's bare `{type parameter}` as
//!   `E0308`, which claims the caller passed the wrong type;
//! - `dep::ident::<u32>(3)` and `let f = dep::ident::<u32>;` — `E0107: function
//!   takes 0 generic arguments but 1 was supplied`, which claims the function is
//!   not generic at all.
//!
//! Neither is true. `BUSTYMETA16` carries the declaration's parameters, so the
//! arity is rustc's and an instantiation that cannot be compiled here says so:
//! this build's image carries no body for a dependency's generic item, and a
//! dependent has nothing to monomorphise. The refusals below are asserted **by
//! name and by parameter**, and the two sentences they replaced are asserted
//! *absent* — a test that only checked the new wording would pass with the old one
//! still reachable.
//!
//! What still works is asserted the same way: a concrete function of the same
//! dependency is called and prints rustc's bytes, and importing a generic one
//! binds.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-fn-params-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The dependency: one function whose second parameter appears nowhere in its
/// signature (so the signature alone cannot count it), one with a single
/// parameter, and one concrete function the dependent must still be able to call.
const DEP: &str = r#"
pub fn ident<T>(v: T) -> T { v }

pub fn only_first<T, U>(a: T) -> T { a }

pub fn plain(v: u32) -> u32 { v + 1 }
"#;

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(&file, DEP).expect("the dependency");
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

/// A dependent this build refuses, with the refusals it must say and the two
/// sentences it must not. The image names the parameter count, so each expected
/// sentence carries it: `only_first` declares two, `ident` one.
fn refused_by_name_and_parameter(src: &str, must_say: &str, name: &str) {
    let dir = scratch(name);
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "{name}: the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, src);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{name}: a call this build cannot instantiate compiled:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "{name}: the refusal is not this build's own:\n{stderr}");
    assert!(stderr.contains(must_say), "{name}: the refusal does not say `{must_say}`:\n{stderr}");
    // The two sentences `BUSTYMETA16` replaced. Each was a claim about the
    // program — a mismatched argument, a function that is not generic — and each
    // is false, so neither may survive anywhere on this path.
    assert!(!stderr.contains("{type parameter}"), "{name}: the argument still meets the callee's type parameter:\n{stderr}");
    assert!(
        !stderr.contains("takes 0 generic arguments") && !stderr.contains("takes 0 type arguments"),
        "{name}: the function still reads as taking no type arguments:\n{stderr}"
    );
}

/// The inferred call: no turbofish, so nothing but the signature names the
/// parameter — and the signature alone cannot, which is why the call used to be
/// `E0308`.
#[test]
fn an_inferred_call_refuses_by_name_and_parameter() {
    refused_by_name_and_parameter(
        r#"
fn main() {
    println!("{}", dep::ident(3u32));
}
"#,
        "`dep::ident` is a generic function of a dependency: it declares 1 type parameter",
        "inferred",
    );
}

/// The turbofish call, which used to be `E0107: takes 0 generic arguments`.
#[test]
fn a_turbofish_call_refuses_by_name_and_parameter() {
    refused_by_name_and_parameter(
        r#"
fn main() {
    println!("{}", dep::ident::<u32>(3));
}
"#,
        "it declares 1 type parameter",
        "turbofish-call",
    );
}

/// The turbofish as a **value**, which instantiates the same way and used to be the
/// same `E0107`.
#[test]
fn a_turbofish_value_refuses_by_name_and_parameter() {
    refused_by_name_and_parameter(
        r#"
fn main() {
    let f = dep::ident::<u32>;
    println!("{}", f(3));
}
"#,
        "it declares 1 type parameter",
        "turbofish-value",
    );
}

/// The count is the declaration's, not the signature's: `U` appears in no parameter
/// and no return, so a record without the parameter list reads `only_first` as
/// taking one. The refusal says two.
#[test]
fn a_parameter_the_signature_never_names_is_still_counted() {
    refused_by_name_and_parameter(
        r#"
fn main() {
    println!("{}", dep::only_first::<u8, u16>(3u8));
}
"#,
        "it declares 2 type parameters",
        "unused-parameter",
    );
}

/// The half that must not regress: a concrete function of the same dependency is
/// called and prints rustc's bytes, so the new field on the record did not disturb
/// an ordinary signature.
#[test]
fn a_concrete_function_of_the_same_dependency_still_runs() {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir);
        assert!(ok, "the dependency did not build:\n{stderr}");
        let out = build_user(
            compiler,
            dir,
            r#"
fn main() {
    println!("{}", dep::plain(3u32));
}
"#,
        );
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "`{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let theirs = build(&rustc(), &scratch("concrete-rustc"));
    let dir = scratch("concrete");
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "exit codes differ");
}

/// A dependent that only *imports* a generic function still builds: naming the item
/// is not instantiating it, and withholding the record would refuse an import —
/// which is the shape the `withheld … generic` route takes and the reason a `fn`
/// record is carried with its parameters rather than left out.
#[test]
fn importing_a_generic_function_binds() {
    let dir = scratch("import");
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
use dep::ident;

fn main() {
    println!("{}", dep::plain(3u32));
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "an unused import of a generic function was refused:\n{stderr}");
}
