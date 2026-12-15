//! A higher-ranked trait bound, `T: for<'de> Deserialize<'de>`.
//!
//! This build erases lifetimes, so a binder over one cannot be *tracked*: the
//! bound is the trait it names, read at the arguments that are left once the
//! lifetimes are dropped, and the obligation at a call is the same one a plain
//! `T: Deserialize` writes. What the binder adds is a promise an impl can fail to
//! make — that it holds for *every* lifetime — and that is checked where rustc
//! checks it, at the call, against the impl that answers. These tests pin both
//! halves: what the erased bound accepts, and the type it must still refuse.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-higher-ranked-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile one program and run it: `(exit code of the run, stdout, stderr)`.
fn run(source: &str, name: &str) -> (Option<i32>, String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    if !built.status.success() {
        return (built.status.code(), String::new(), stderr);
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        stderr,
    )
}

/// `(exit code, stderr)` for a program expected to be refused before it runs.
fn refuse(source: &str, name: &str) -> (Option<i32>, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// Whether `rustc` refuses a program with `code`, so a refusal this build makes
/// can be compared with the compiler whose behaviour is the contract.
fn rustc_refuses(source: &str, code: &str, name: &str) -> bool {
    let dir = scratch(&format!("rustc-{name}"));
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new("rustc")
        .args(["--crate-name", "probe", "--edition=2021", "--emit=metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("rustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    !built.status.success() && String::from_utf8_lossy(&built.stderr).contains(code)
}

/// The serde shape: a trait with a lifetime parameter, a function that asks for it
/// under a `for<'a>` binder, and a call with a type implemented at every lifetime.
/// The binder is erased with the lifetime it binds, so the bound is checked as the
/// trait, and the type that implements it for every lifetime is accepted and runs —
/// rustc prints the same `7`.
#[test]
fn a_higher_ranked_bound_is_satisfied_by_an_impl_for_every_lifetime() {
    let (status, stdout, stderr) = run(
        r#"
trait Tr<'a> {
    fn get(&self) -> u8;
}

struct Owned(u8);

impl<'a> Tr<'a> for Owned {
    fn get(&self) -> u8 {
        self.0
    }
}

fn need<T: for<'a> Tr<'a>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&Owned(7)));
}
"#,
        "every-lifetime",
    );
    assert_eq!(status, Some(0), "the program compiles and runs; stderr: {stderr}");
    assert_eq!(stdout, "7\n", "the erased bound reads the impl's method");
}

/// The same obligation written without a binder, `T: Tr<'de>` under a lifetime
/// parameter of the item: serde writes both spellings, and a list that held only a
/// lifetime names no argument once the lifetime is erased.
#[test]
fn a_bound_whose_list_held_only_a_lifetime_is_the_trait() {
    let (status, stdout, stderr) = run(
        r#"
trait Tr<'a> {
    fn get(&self) -> u8;
}

struct Owned(u8);

impl<'a> Tr<'a> for Owned {
    fn get(&self) -> u8 {
        self.0
    }
}

fn need<'de, T: Tr<'de>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&Owned(7)));
}
"#,
        "plain-lifetime",
    );
    assert_eq!(status, Some(0), "a lifetime argument alone names no argument; stderr: {stderr}");
    assert_eq!(stdout, "7\n", "and the bound is the trait it named");
}

/// A type with no impl at all is refused with rustc's own code, so the erased bound
/// is still a bound: the whole point of the feature is the obligation at the call,
/// and a compiler that accepted every argument here would be accepting more than it
/// checked.
#[test]
fn a_higher_ranked_bound_refuses_a_type_with_no_impl() {
    let source = r#"
trait Tr<'a> {
    fn get(&self) -> u8;
}

struct NotIt(u8);

fn need<T: for<'a> Tr<'a>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&NotIt(7)));
}
"#;
    let (code, stderr) = refuse(source, "no-impl");
    assert_eq!(code, Some(1), "a type with no impl is refused:\n{stderr}");
    assert!(stderr.contains("E0277"), "with rustc's code for an unmet bound:\n{stderr}");
    assert!(rustc_refuses(source, "E0277", "no-impl"), "and rustc refuses it under the same code");
}

/// The half the binder adds. `impl Tr<'static> for X` is a promise about one
/// lifetime; `for<'a> Tr<'a>` asks for every one, and with lifetimes erased the two
/// impls are the same row — so the call is refused by name, naming the lifetime the
/// impl wrote. rustc refuses the same program, for the same reason.
#[test]
fn a_bound_for_every_lifetime_refuses_an_impl_for_one_lifetime() {
    let source = r#"
trait Tr<'a> {
    fn get(&self) -> u8;
}

struct Owned(u8);

impl<'a> Tr<'a> for Owned {
    fn get(&self) -> u8 {
        self.0
    }
}

struct OnlyStatic(u8);

impl Tr<'static> for OnlyStatic {
    fn get(&self) -> u8 {
        self.0
    }
}

fn need<T: for<'a> Tr<'a>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&OnlyStatic(9)));
}
"#;
    let (code, stderr) = refuse(source, "one-lifetime");
    assert_eq!(code, Some(1), "an impl for one lifetime does not answer a bound for every one:\n{stderr}");
    // `BUSTY003` is the code for "rustc refuses this too, with no code of its own",
    // which is exactly this shape: not a surface this build lacks, and not a defect.
    assert!(
        stderr.contains("BUSTY003") && stderr.contains("higher-ranked bound") && stderr.contains("'static"),
        "and the refusal names the higher-ranked shape and the lifetime the impl wrote:\n{stderr}"
    );
    // rustc refuses the same program, uncoded: `implementation of `Tr` is not
    // general enough`. A refusal only this build made would be a wrong refusal.
    assert!(rustc_refuses(source, "is not general enough", "one-lifetime"), "and rustc refuses it as not general enough");
}

/// The bound is the promise about lifetimes only. `impl Tr<'static> for X` is a
/// perfectly good impl of what `Tr<'static>` asks, and a use that writes that one
/// lifetime takes it: the refusal above is about the binder, not about the impl.
#[test]
fn an_impl_for_one_lifetime_answers_a_bound_for_that_lifetime() {
    let (status, stdout, stderr) = run(
        r#"
trait Tr<'a> {
    fn get(&self) -> u8;
}

struct OnlyStatic(u8);

impl Tr<'static> for OnlyStatic {
    fn get(&self) -> u8 {
        self.0
    }
}

fn need<'de, T: Tr<'de>>(t: &T) -> u8 {
    t.get()
}

fn main() {
    println!("{}", need(&OnlyStatic(9)));
}
"#,
        "one-lifetime-use",
    );
    assert_eq!(status, Some(0), "the plain bound accepts the impl it names; stderr: {stderr}");
    assert_eq!(stdout, "9\n", "and reads its method");
}
