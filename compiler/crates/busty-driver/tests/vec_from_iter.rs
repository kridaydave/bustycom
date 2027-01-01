//! `Vec::from_iter` is the prelude's `FromIterator::from_iter` for a vector, and a
//! call in an open or concrete body lowers the same walk `into_iter().collect()`
//! takes — including a `Punctuated` whose `IntoIterator` has both by-value and
//! by-reference impls.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-vec-from-iter-{}-{name}", std::process::id()));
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
fn vec_from_iter_collects_a_vec() {
    let out = run_program(
        "vec",
        "fn main() {\n    let v: Vec<u8> = Vec::from_iter(vec![1u8, 2, 3]);\n    println!(\"{}\", v.len());\n}\n",
    );
    assert_eq!(out, "3\n");
}

#[test]
fn vec_from_iter_collects_a_bag_with_a_by_value_into_iter() {
    let out = run_program(
        "bag",
        r#"pub struct Bag<T>(Vec<T>);
impl<T> IntoIterator for Bag<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
}
impl<'a, T> IntoIterator for &'a Bag<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}
fn main() {
    let v: Vec<u8> = Vec::from_iter(Bag(vec![4u8, 5]));
    println!("{}", v.len());
}
"#,
    );
    assert_eq!(out, "2\n");
}
