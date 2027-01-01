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
