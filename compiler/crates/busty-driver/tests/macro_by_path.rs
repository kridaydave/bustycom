//! Another crate's `macro_rules!` macro invoked by *path*.
//!
//! An imported macro was reachable (`use dep::shout;` then `shout!()`), and a path
//! was not: `dep::shout!()` at item position looked the whole string up as a
//! textual name, and the absolute spelling — which is what an arm of the
//! dependency's own macro writes for `$crate::name!` — was refused outright. That
//! is `anyhow::bail!`, whose expansion is `$crate::__anyhow!` one level in; the
//! type machinery around it already worked.
//!
//! These tests are the spellings a dependent writes and the ones a dependency's own
//! arms write, plus the guard the other direction: a macro the image does not carry
//! is refused by name rather than expanded to nothing.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-macro-by-path-{}-{name}", std::process::id()));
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

/// A `#[macro_export] macro_rules!` a macro expansion wrote is a crate-root
/// export a dependent can import by path.
#[test]
fn a_macro_exported_from_an_expansion_reaches_a_dependent() {
    agrees_with_rustc(
        "macro_rules! define { () => {\n    #[macro_export]\n    macro_rules! q { () => { 7 } }\n} }\ndefine!();\n",
        "use dep::q;\nfn main() { println!(\"{}\", q!()); }\n",
        "exported_from_expansion",
    );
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

const VOICE: &str = r#"
pub fn helper() -> i64 {
    41
}

#[macro_export]
macro_rules! say {
    () => {
        7
    };
    ($e:expr) => {
        $e + 1
    };
}

#[macro_export]
macro_rules! def_fn {
    ($name:ident, $v:expr) => {
        pub fn $name() -> i64 {
            $v
        }
    };
}

#[macro_export]
macro_rules! __inner {
    ($e:expr) => {
        $e * 2
    };
}

// The `anyhow::bail!` shape: an exported macro reaching a sibling by `$crate`.
#[macro_export]
macro_rules! twice {
    ($e:expr) => {
        $crate::__inner!($e)
    };
}

#[macro_export]
macro_rules! def_method {
    ($name:ident) => {
        pub fn $name(&self) -> i64 {
            12
        }
    };
}

#[macro_export]
macro_rules! call_through {
    ($t:ty, $f:path) => {
        ($f as fn() -> $t)()
    };
}
"#;

/// `dep::name!()` in an expression, in a function's body, and at item position,
/// with arguments that are a literal, a type and a path.
#[test]
fn a_dependencys_macro_is_reachable_by_path() {
    agrees_with_rustc(
        VOICE,
        r#"
dep::def_fn!(eight, 8);

struct Tagged;

impl Tagged {
    dep::def_method!(one);
}

fn body() -> i64 {
    dep::say!(2)
}

fn main() {
    println!("{}", dep::say!(1));
    println!("{}", body());
    println!("{} {}", eight(), Tagged.one());
}
"#,
        "path-shapes",
    );
}

/// `$crate::name!` inside the dependency's own arm: what an expansion of
/// `dep::name!` carries is an absolute path into the crate that wrote it, and that
/// path has to resolve in the dependent.
#[test]
fn a_crates_own_macro_reaches_its_sibling_by_crate_path() {
    agrees_with_rustc(
        VOICE,
        r#"
fn main() {
    println!("{}", dep::twice!(5));
    println!("{}", dep::call_through!(i64, dep::helper));
    println!("{} {}", eight(), Tagged.one());
}

dep::def_fn!(eight, 8);

struct Tagged;

impl Tagged {
    dep::def_method!(one);
}
"#,
        "crate-path",
    );
}

/// The guard the other direction: a name the dependency's image does not carry is
/// refused by name, never expanded to nothing. rustc refuses the same program
/// (`E0433`), so a build that accepted it would print a different one.
#[test]
fn a_macro_the_image_does_not_carry_is_refused_by_name() {
    let dep = VOICE;
    let user = r#"
fn main() {
    println!("{}", dep::nope!(1));
}
"#;
    let dir = scratch("not-carried");
    let (ok, stderr) = build_dep(&bustc(), &dir, dep);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, user);
    let sentence = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a macro the image does not carry was accepted:\n{sentence}");
    // `BUSTY002`, not rustc's `E0433`, and the reason is a fact about the image
    // rather than about the program: a crate's namespace at a path is its
    // `#[macro_export]` set *and* whatever it re-exported, and the image carries no
    // record of a macro re-exported out of another crate. So a missing name cannot
    // be proved absent — `a_reexported_macro_is_not_called_absent` is the program,
    // which rustc builds and runs, that proves it.
    assert!(sentence.contains("BUSTY002"), "the refusal carries no code:\n{sentence}");
    assert!(
        sentence.contains("cannot be proved absent"),
        "the refusal does not say why this build cannot answer, rather than claiming the name is gone:\n{sentence}"
    );
    assert!(sentence.contains("`nope!`"), "the refusal does not name the macro:\n{sentence}");
    assert!(sentence.contains("`dep`"), "the refusal does not name the crate it asked:\n{sentence}");
    // Narrowed, not deleted: the sentence this row used to carry — one generic
    // "not expanded in this build" with no account of the crate — must not answer.
    assert!(
        !sentence.contains("the macro path `dep::nope!"),
        "the generic path refusal still answers a crate whose exported set is in hand:\n{sentence}"
    );
    // The same row at item position, which resolves through a different site: the
    // item walk, whose name is one joined string.
    let dir = scratch("not-carried-item");
    let (ok, stderr) = build_dep(&bustc(), &dir, dep);
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        "dep::nope!(x);\n\nfn main() {}\n",
    );
    let sentence = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "an item-position call of a missing macro was accepted:\n{sentence}");
    assert!(
        sentence.contains("BUSTY002") && sentence.contains("cannot be proved absent") && sentence.contains("`nope!`"),
        "the item-position refusal is not the image-gap refusal naming the macro:\n{sentence}"
    );
    // rustc's own answer, so the refusal is not accepting a program it refuses.
    let theirs = build_dep(&rustc(), &scratch("not-carried-rustc"), dep);
    assert!(theirs.0, "rustc refused the dependency:\n{}", theirs.1);
    let refused = build_user(&rustc(), &scratch("not-carried-rustc"), user);
    assert!(!refused.status.success(), "rustc accepted a macro call this build refuses");
}

/// **The row above cannot be `E0433`, and this is the program that says so.** A
/// crate that re-exports another crate's macro — `pub use inner::m;` — is reachable
/// by path in rustc, and its image here carries the re-export as no record at all,
/// so a name missing from the `#[macro_export]` set cannot be proved absent. rustc
/// builds and runs the program below; this build declines it by name. A test pinning
/// `E0433` for `dep::nope!` would have made this refusal a false statement about a
/// correct program, in the direction no lane can see.
#[test]
fn a_reexported_macro_is_not_called_absent() {
    let inner = r#"
#[macro_export]
macro_rules! m {
    () => {
        5
    };
}
"#;
    let mid = r#"
#[macro_export]
macro_rules! own {
    () => {
        1
    };
}

pub use inner::m;
"#;
    let dir = scratch("reexport");
    let (ok, stderr) = build_dep(&bustc(), &dir, inner);
    assert!(ok, "the inner dependency did not build:\n{stderr}");
    let inner_lib = dir.join("libdep.rlib");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--crate-name", "mid", "--crate-type", "lib", "--emit=link,metadata"])
        .arg("--extern")
        .arg(format!("inner={}", inner_lib.display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("libmid.rlib"))
        .arg({
            let file = dir.join("mid.rs");
            std::fs::write(&file, mid).expect("the middle crate");
            file
        })
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the re-exporting crate did not build:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let user = "fn main() {\n    println!(\"{}\", mid::m!());\n}\n";
    let file = dir.join("probe.rs");
    std::fs::write(&file, user).expect("the program");
    let refused = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("mid={}", dir.join("libmid.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let sentence = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        sentence.contains("BUSTY002") && sentence.contains("cannot be proved absent"),
        "a name this build cannot prove absent was answered with something other than the image-gap refusal:\n{sentence}"
    );
    // rustc's answer is the opposite one, and that is the whole point of the pin.
    let theirs = build_dep(&rustc(), &scratch("reexport-rustc"), inner);
    assert!(theirs.0, "rustc refused the inner dependency:\n{}", theirs.1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A statement-position macro path a transcriber wrote (`$crate::first!()`)
/// expands to statements, exactly as a bare statement macro does — quote's
/// `quote_each_token!` expansion is a sequence of these.
#[test]
fn a_statement_macro_reached_by_crate_path_splices_statements() {
    agrees_with_rustc(
        r#"#[macro_export]
macro_rules! first { () => { let a = 40; }; }
#[macro_export]
macro_rules! second { () => { let b = 2; }; }
#[macro_export]
macro_rules! pair {
    () => {
        $crate::first!();
        $crate::second!();
    };
}
"#,
        "fn main() {\n    dep::pair!();\n    println!(\"ok\");\n}\n",
        "statement_macro_path",
    );
}

/// A unit struct with a const parameter is a value through a qualified path
/// just as through its bare name (`::quote::__private::HasIterator::<false>`).
#[test]
fn a_qualified_const_unit_struct_is_a_value() {
    agrees_with_rustc(
        "pub mod hidden {\n    pub struct Flag<const B: bool>;\n}\n",
        "fn main() {\n    let _f = dep::hidden::Flag::<true>;\n    println!(\"ok\");\n}\n",
        "qualified_const_unit_struct",
    );
}
