//! A reference-taking extension trait's method must not be shadowed by a blanket
//! `Iterator`-bounded impl on the builtin sequence model, and a qualified trait
//! call on a parameter's bound must dispatch on the written `Self`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-ref-bound-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_program(name: &str, src: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, src).expect("the program");
    let binary = dir.join("probe");
    let out = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(&binary)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(out.status.success(), "{name}: {}\n{}", String::from_utf8_lossy(&out.stderr), src);
    let ran = Command::new(&binary).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn an_iterator_blanket_impl_does_not_shadow_a_reference_method() {
    let out = run_program(
        "blanket",
        r#"pub trait ExtIterator: Iterator { fn q(self) -> u8; }
impl<T: Iterator> ExtIterator for T { fn q(self) -> u8 { 0 } }
pub trait ExtRef { fn q(&self) -> u8; }
impl<T: ?Sized> ExtRef for T { fn q(&self) -> u8 { 1 } }
fn call(t: &Vec<u8>) -> u8 { t.q() }
fn main() {
    let v: Vec<u8> = vec![1, 2];
    println!("{}", call(&v));
}
"#,
    );
    assert_eq!(out, "1\n");
}

#[test]
fn a_reference_impl_method_calls_through_its_bound() {
    let out = run_program(
        "bound",
        r#"pub trait Tr<'q> {
    type I: Iterator;
    fn q(&'q self) -> (Self::I, u8);
}
impl<'q, T: Tr<'q> + ?Sized> Tr<'q> for &T {
    type I = T::I;
    fn q(&'q self) -> (Self::I, u8) {
        <T as Tr>::q(*self)
    }
}
fn main() {
    println!("ok");
}
"#,
    );
    assert_eq!(out, "ok\n");
}

fn run_against_dep(name: &str, dep: &str, app: &str) -> String {
    let dir = scratch(name);
    std::fs::write(dir.join("dep.rs"), dep).expect("the dependency");
    let built = Command::new(bustc())
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link", "-o"])
        .arg(dir.join("libdep.rlib"))
        .arg(dir.join("dep.rs"))
        .output()
        .expect("the compiler runs");
    assert!(built.status.success(), "{name}: {}\n{dep}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("main.rs"), app).expect("the program");
    let binary = dir.join("probe");
    let built = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(&binary)
        .arg(dir.join("main.rs"))
        .output()
        .expect("the compiler runs");
    assert!(built.status.success(), "{name}: {}\n{app}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_cross_crate_reference_impl_dispatches_on_the_written_self() {
    let dep = r#"pub struct Base(pub u32);
pub trait Describe { fn describe(&self) -> u32; }
impl Describe for Base { fn describe(&self) -> u32 { self.0 } }
impl<T: Describe + ?Sized> Describe for &T { fn describe(&self) -> u32 { 7 } }
"#;
    let app = r#"use dep::{Base, Describe};
fn main() {
    let b = Base(5);
    let r = &b;
    println!("{} {}", <&Base as Describe>::describe(&r), b.describe());
}
"#;
    assert_eq!(run_against_dep("ref-dispatch", dep, app), "7 5\n");
    let unqualified = r#"use dep::{Base, Describe};
fn main() {
    let b = Base(5);
    let r = &b;
    println!("{} {}", Describe::describe(&r), b.describe());
}
"#;
    assert_eq!(run_against_dep("ref-dispatch-unqualified", dep, unqualified), "7 5\n");
}

#[test]
fn a_cross_crate_reference_impl_delegates_through_its_bound() {
    let dep = r#"pub struct Base(pub u32);
pub trait Describe { fn describe(&self) -> u32; }
impl Describe for Base { fn describe(&self) -> u32 { self.0 } }
impl<T: Describe + ?Sized> Describe for &T { fn describe(&self) -> u32 { (**self).describe() + 1 } }
"#;
    let app = r#"use dep::{Base, Describe};
fn main() {
    let b = Base(5);
    let r = &b;
    println!("{} {}", <&Base as Describe>::describe(&r), b.describe());
}
"#;
    assert_eq!(run_against_dep("ref-delegate", dep, app), "6 5\n");
    let unqualified = r#"use dep::{Base, Describe};
fn main() {
    let b = Base(5);
    let r = &b;
    println!("{} {}", Describe::describe(&r), b.describe());
}
"#;
    assert_eq!(run_against_dep("ref-delegate-unqualified", dep, unqualified), "6 5\n");
}
