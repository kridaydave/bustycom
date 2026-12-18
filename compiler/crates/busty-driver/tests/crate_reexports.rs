//! The two re-export forms that name a **crate** rather than an item:
//! `pub use quote;` and `extern crate self as syn;`.
//!
//! `pub use quote;` binds the dependency's whole root under its own name (and
//! `pub use quote as q;` under another), so a dependent that names
//! `mid::quote::Item` reaches the same crate `quote::Item` does — not a module of
//! `mid`'s that happens to share the name. `extern crate self as syn;` gives the
//! crate being compiled its own name inside itself, which is how `syn` writes
//! `use syn::Token;` in its nested `scan_expr` module.
//!
//! A re-export that bound the wrong crate would type-check where a name is read and
//! fail at the call, so every acceptance here is checked by *running* the consumer
//! and comparing rustc's bytes, and the collision shapes assert the refusal: a local
//! module of the re-exported name must not capture `mid::inner::…`, a second
//! `pub use inner;` is rustc's duplicate, and an alias a nested module wrote is
//! `E0603` outside it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-crate-reexports-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(args: &[&str], source: &Path, dir: &Path) -> (bool, String) {
    let built = Command::new(bustc())
        .args(["--edition=2021"])
        .args(args)
        .arg("--out-dir")
        .arg(dir)
        .arg(source)
        .output()
        .expect("the compiler runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// A library crate holding `body`, built as an rlib against `externs`, answering
/// its archive path.
fn library(dir: &Path, name: &str, body: &str, externs: &[(&str, &Path)]) -> PathBuf {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, body).expect("the library source");
    let mut args: Vec<String> = vec![
        "--crate-name".into(),
        name.into(),
        "--crate-type".into(),
        "lib".into(),
        "--emit=link,metadata".into(),
    ];
    for (crate_name, path) in externs {
        args.push("--extern".into());
        args.push(format!("{crate_name}={}", path.display()));
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, stderr) = compile(&borrowed, &file, dir);
    assert!(ok, "the library `{name}` did not build:\n{stderr}");
    let archive = dir.join(format!("lib{name}.rlib"));
    assert!(archive.is_file(), "the library `{name}` wrote no archive");
    archive
}

/// Build a binary against the given `--extern` crates and run it: its stdout.
fn run_binary(dir: &Path, source: &str, externs: &[(&str, &Path)], name: &str) -> String {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the program");
    let mut args: Vec<String> = vec!["--crate-name".into(), name.into(), "--crate-type".into(), "bin".into(), "--emit=link".into()];
    for (crate_name, path) in externs {
        args.push("--extern".into());
        args.push(format!("{crate_name}={}", path.display()));
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, stderr) = compile(&borrowed, &file, dir);
    assert!(ok, "the program did not build:\n{stderr}");
    let ran = Command::new(dir.join(name)).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(dir);
    assert!(ran.status.success(), "the program exited {:?}:\n{}", ran.status.code(), String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// `pub use inner;` re-exports the whole crate, and the consumer — which depends on
/// `mid` alone, exactly as cargo hands a dependent only its direct dependencies —
/// reaches it through the re-export.
#[test]
fn a_crate_reexported_by_its_own_name_crosses() {
    let dir = scratch("own-name");
    let inner = library(
        &dir,
        "inner",
        "pub fn seven() -> u8 { 7 }\npub mod sub { pub fn eleven() -> u8 { 11 } }\n",
        &[],
    );
    let mid = library(&dir, "mid", "pub use inner;\n", &[("inner", inner.as_path())]);
    let stdout = run_binary(
        &dir,
        "fn main() { println!(\"{}\", mid::inner::seven()); println!(\"{}\", mid::inner::sub::eleven()); }\n",
        &[("mid", mid.as_path())],
        "app",
    );
    assert_eq!(stdout, "7\n11\n");
}

/// `pub use inner as other;` binds the alias, and the crate behind it is the same
/// crate: the call runs the dependency's own code.
#[test]
fn a_crate_reexported_under_another_name_crosses() {
    let dir = scratch("renamed");
    let inner = library(&dir, "inner", "pub fn seven() -> u8 { 7 }\n", &[]);
    let mid = library(&dir, "mid", "pub use inner as other;\n", &[("inner", inner.as_path())]);
    let stdout = run_binary(&dir, "fn main() { println!(\"{}\", mid::other::seven()); }\n", &[("mid", mid.as_path())], "app");
    assert_eq!(stdout, "7\n");
}

/// The wrong-answer direction: a module of the consumer's own that shares the
/// re-exported name must not capture the path, and the re-exported path must not
/// make the bare crate name reachable — `inner` is not in this crate's extern
/// prelude, and rustc refuses `inner::seven()` here.
#[test]
fn a_local_module_of_the_reexported_name_does_not_capture_the_path() {
    let dir = scratch("shadow");
    let inner = library(&dir, "inner", "pub fn seven() -> u8 { 7 }\n", &[]);
    let mid = library(&dir, "mid", "pub use inner;\n", &[("inner", inner.as_path())]);
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() { println!(\"{}\", mid::inner::seven()); }\n").expect("the program");
    let (ok, stderr) = compile(
        &["--crate-name", "app", "--crate-type", "bin", "--emit=link", "--extern", &format!("mid={}", mid.display())],
        &file,
        &dir,
    );
    assert!(ok, "the re-exported path did not resolve:\n{stderr}");

    let local = "mod inner { pub fn seven() -> u8 { 99 } }\nfn main() { println!(\"{}\", mid::inner::seven()); }\n";
    std::fs::write(&file, local).expect("the program");
    let (ok, stderr) = compile(
        &["--crate-name", "app2", "--crate-type", "bin", "--emit=link", "--extern", &format!("mid={}", mid.display())],
        &file,
        &dir,
    );
    assert!(ok, "a local `mod inner` made the re-exported path unresolved:\n{stderr}");
    let ran = Command::new(dir.join("app2")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n", "the local module captured the re-exported path");

    let dir = scratch("bare");
    let inner = library(&dir, "inner", "pub fn seven() -> u8 { 7 }\n", &[]);
    let mid = library(&dir, "mid", "pub use inner;\npub fn seven() -> u8 { 7 }\n", &[("inner", inner.as_path())]);
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() { println!(\"{}\", inner::seven()); }\n").expect("the program");
    let (ok, stderr) = compile(
        &["--crate-name", "app3", "--crate-type", "bin", "--emit=link", "--extern", &format!("mid={}", mid.display())],
        &file,
        &dir,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "a bare `inner` resolved though the crate was never handed over:\n{stderr}");
    assert!(stderr.contains("E0433"), "the refusal is a resolution failure:\n{stderr}");
}

/// A second `pub use inner;` in one module is rustc's duplicate import, not a
/// second acceptance of the same path.
#[test]
fn a_second_reexport_of_one_crate_is_refused() {
    let dir = scratch("duplicate");
    let inner = library(&dir, "inner", "pub fn seven() -> u8 { 7 }\n", &[]);
    let file = dir.join("mid.rs");
    std::fs::write(&file, "pub use inner;\npub use inner;\n").expect("the library source");
    let (ok, stderr) = compile(
        &["--crate-name", "mid", "--crate-type", "lib", "--emit=metadata", "--extern", &format!("inner={}", inner.display())],
        &file,
        &dir,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "a duplicate re-export of one crate built:\n{stderr}");
    assert!(stderr.contains("defined multiple times"), "rustc's duplicate:\n{stderr}");
}

/// `extern crate self as syn;` names the crate inside itself, so a nested module
/// reaches the crate root through the alias — the shape `syn`'s `scan_expr` writes.
#[test]
fn a_crate_names_itself_and_reaches_its_own_root() {
    let dir = scratch("self-alias");
    let source = "\
extern crate self as me;

pub mod parse { pub struct Token { pub n: u8 } }

mod scan_expr {
    use me::parse::Token;
    pub fn tick(t: Token) -> u8 { t.n + 1 }
}

fn main() { println!(\"{}\", me::scan_expr::tick(me::parse::Token { n: 7 })); }
";
    std::fs::write(dir.join("main.rs"), source).expect("the program");
    let (ok, stderr) = compile(&["--crate-name", "me", "--crate-type", "bin", "--emit=link"], &dir.join("main.rs"), &dir);
    assert!(ok, "the self-alias program did not build:\n{stderr}");
    let ran = Command::new(dir.join("me")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "8\n");
}

/// The alias is the module's own name: a nested `extern crate self as r;` is
/// `E0603` outside the module that wrote it, so `pub` is what widens it.
#[test]
fn a_self_alias_is_private_to_its_module() {
    let dir = scratch("self-alias-private");
    let source = "pub fn seven() -> u8 { 7 }\nmod m { extern crate self as r; }\nfn main() { println!(\"{}\", m::r::seven()); }\n";
    std::fs::write(dir.join("main.rs"), source).expect("the program");
    let (ok, stderr) = compile(&["--crate-name", "priv", "--crate-type", "bin", "--emit=link"], &dir.join("main.rs"), &dir);
    assert!(!ok, "an alias leaked out of its module:\n{stderr}");
    assert!(stderr.contains("E0603"), "rustc's privacy code:\n{stderr}");

    let widened = "pub fn seven() -> u8 { 7 }\nmod m { pub extern crate self as r; }\nfn main() { println!(\"{}\", m::r::seven()); }\n";
    std::fs::write(dir.join("main.rs"), widened).expect("the program");
    let (ok, stderr) = compile(&["--crate-name", "widened", "--crate-type", "bin", "--emit=link"], &dir.join("main.rs"), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "a `pub extern crate self as r;` did not reach the root:\n{stderr}");
}

/// `extern crate self;` has no name to bind and rustc refuses it with no code;
/// this build refuses it in rustc's words.
#[test]
fn self_without_a_rename_is_refused() {
    let dir = scratch("self-plain");
    std::fs::write(dir.join("main.rs"), "extern crate self;\nfn main() {}\n").expect("the program");
    let (ok, stderr) = compile(&["--crate-name", "plain", "--crate-type", "bin", "--emit=link"], &dir.join("main.rs"), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "`extern crate self;` built:\n{stderr}");
    assert!(stderr.contains("`extern crate self;` requires renaming"), "rustc's sentence:\n{stderr}");
}

/// `extern crate dep as d;` at the crate root binds the dependency under the alias,
/// and `d::…` is the dependency's own code.
#[test]
fn a_dependency_extern_crate_alias_at_the_root_binds() {
    let dir = scratch("dep-alias");
    let dep = library(&dir, "dep", "pub fn seven() -> u8 { 7 }\n", &[]);
    let stdout = run_binary(
        &dir,
        "extern crate dep as d;\nfn main() { println!(\"{}\", d::seven()); }\n",
        &[("dep", dep.as_path())],
        "app",
    );
    assert_eq!(stdout, "7\n");
}

/// The wrong-value direction, one line from the reviewer's program: a one-segment `use`
/// inside a function names the module the enclosing module declares, **not** the crate of
/// that name the extern prelude also holds. rustc prints `99`, and the version of this
/// resolver that consulted the extern prelude first printed `7` — a value change no
/// refusal row could see.
#[test]
fn a_use_of_a_name_the_module_declares_is_not_the_crate_of_that_name() {
    let dir = scratch("declared-name");
    let helper = library(&dir, "helper", "pub fn seven() -> u8 { 7 }\n", &[]);
    let source = "\
mod m {
    pub mod helper {
        pub fn seven() -> u8 { 99 }
    }

    pub fn f() -> u8 {
        use helper;
        helper::seven()
    }
}

fn main() {
    println!(\"{}\", m::f());
    println!(\"{}\", helper::seven());
}
";
    std::fs::write(dir.join("main.rs"), source).expect("the program");
    let (ok, stderr) = compile(
        &["--crate-name", "shadow", "--crate-type", "bin", "--emit=link", "--extern", &format!("helper={}", helper.display())],
        &dir.join("main.rs"),
        &dir,
    );
    assert!(ok, "the program did not build:\n{stderr}");
    let ran = Command::new(dir.join("shadow")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "99\n7\n", "the `use` bound the crate instead of the module");
}
