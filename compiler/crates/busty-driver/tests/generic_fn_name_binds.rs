//! A dependency's generic function may be **named** and may not be **called**.
//!
//! The withheld table refuses a name wherever it is written, which is right for an
//! item whose body does not cross and wrong for the one thing naming it costs
//! nothing: `use dep::ident;` is a program rustc runs, and a crate that re-exports a
//! dependency's generic function failed to compile for a reason that has nothing to
//! do with what it does. So the name binds in the value namespace and the *value* is
//! refused — a call, a turbofish instantiation, or the item taken as a function
//! pointer — each by name and by crate.
//!
//! The sentences this replaced, all of which said something about the program rather
//! than about the compiler: `E0308 expected {type parameter}, found u32`,
//! `E0107 this function takes 0 type arguments`, and
//! ``using `dep::ident` as a value (a function pointer)``.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-generic-name-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The dependency: a generic function at the crate root, one in a public module,
/// and a concrete function the dependent must still call.
///
/// Each generic body here is one this build's **body format** does not spell — a
/// literal assigned to a local — so the withheld refusal these tests are about is
/// the one that fires. A body the format does spell crosses and is called: that is
/// `tests/carried_body.rs`, and its acceptance is a program printing rustc's bytes.
const DEP: &str = r#"
fn helper() {}
pub fn ident<T>(v: T) -> T { let _f: fn() = helper; let d = 1u64; let _ = 2u64 / d; v }

pub fn plain(v: u32) -> u32 { v + 1 }

pub mod geo {
    fn helper() {}
    pub fn wide<T>(v: T) -> T { let _f: fn() = helper; let d = 1u64; let _ = 2u64 / d; v }
}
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

/// A dependent this build refuses, with the sentence it must say and the three it
/// must not: the two type errors the boundary used to wear, and the plain
/// "cannot name it" the withheld table alone gave.
fn refused_by_name(src: &str, must_say: &str, name: &str) {
    let dir = scratch(name);
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "{name}: the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, src);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{name}: a shape this build cannot instantiate compiled:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "{name}: the refusal is not this build's own:\n{stderr}");
    assert!(stderr.contains(must_say), "{name}: the refusal does not say `{must_say}`:\n{stderr}");
    for old in ["{type parameter}", "takes 0 type arguments", "takes 0 generic arguments", "cannot name it yet"] {
        assert!(!stderr.contains(old), "{name}: the refusal still says `{old}`:\n{stderr}");
    }
}

/// The reason this slice exists: importing the name is not calling it.
#[test]
fn importing_a_generic_function_binds() {
    let dir = scratch("import");
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
#[allow(unused_imports)]
use dep::ident;

fn main() {
    println!("{}", dep::plain(3u32));
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "a program that only names a generic function was refused:\n{stderr}");
}

/// The same rule for a function in a dependency's public module, which is the shape a
/// crate actually writes (`use serde_json::ser;`).
#[test]
fn importing_from_a_dependency_module_binds() {
    let dir = scratch("import-module");
    let (ok, stderr) = build_dep(&bustc(), &dir);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
#[allow(unused_imports)]
use dep::geo::wide;

fn main() {
    println!("{}", dep::plain(3u32));
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "a module import of a generic function was refused:\n{stderr}");
}

/// The inferred call, refused by name and by crate.
#[test]
fn an_inferred_call_is_refused_by_name() {
    refused_by_name(
        r#"
fn main() {
    println!("{}", dep::ident(3u32));
}
"#,
        "`dep::ident` is a generic function `dep` declares",
        "inferred",
    );
}

/// The turbofish, refused by the same name rather than taught an arity of zero.
#[test]
fn a_turbofish_call_is_refused_by_name() {
    refused_by_name(
        r#"
fn main() {
    println!("{}", dep::ident::<u32>(3));
}
"#,
        "the instantiation a written type argument names",
        "turbofish",
    );
}

/// The item taken as a value: one address is one instantiation's, and there is no
/// instantiation to take.
#[test]
fn a_value_taken_from_a_generic_function_is_refused_by_name() {
    refused_by_name(
        r#"
fn main() {
    let f = dep::ident;
    println!("{}", f(3));
}
"#,
        "a call to it — or a value taken from it",
        "value",
    );
}

/// What must not regress: a concrete function of the same dependency is called and
/// prints rustc's bytes, so binding a name in the value namespace disturbed nothing.
#[test]
fn a_concrete_function_of_the_same_dependency_still_runs() {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir);
        assert!(ok, "the dependency did not build:\n{stderr}");
        let out = build_user(
            compiler,
            dir,
            r#"
#[allow(unused_imports)]
use dep::ident;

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
