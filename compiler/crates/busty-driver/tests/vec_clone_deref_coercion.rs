//! `Vec::clone(&self.inner)` deref-coerces its argument to the vector. The
//! clone must walk through the reference and any smart pointer or user `Deref`
//! wrapper rather than resolving `Rc::clone` or leaving the wrapper's type.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn compile_and_run(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-vec-clone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the Vec::clone deref coercion compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn vec_clone_through_rc_reaches_the_vector() {
    let out = compile_and_run(
        "rc",
        r#"
use std::rc::Rc;

#[derive(Clone)]
enum TokenTree {
    Leaf(u8),
    Other,
}

struct RcVec<T> {
    inner: Rc<Vec<T>>,
}

struct RcVecBuilder<T> {
    inner: Vec<T>,
}

impl<T> RcVec<T> {
    fn make_owned(mut self) -> RcVecBuilder<T>
    where
        T: Clone,
    {
        let vec = if let Some(owned) = Rc::get_mut(&mut self.inner) {
            std::mem::take(owned)
        } else {
            Vec::clone(&self.inner)
        };
        RcVecBuilder { inner: vec }
    }
}

fn main() {
    let r = RcVec { inner: Rc::new(vec![TokenTree::Leaf(1), TokenTree::Other]) };
    println!("{}", r.make_owned().inner.len());
}
"#,
    );
    assert_eq!(out, "2\n");
}

#[test]
fn vec_clone_through_user_deref_reaches_the_vector() {
    let out = compile_and_run(
        "deref",
        r#"
use std::ops::Deref;

struct W(Vec<u32>);

impl Deref for W {
    type Target = Vec<u32>;

    fn deref(&self) -> &Vec<u32> {
        &self.0
    }
}

struct S {
    inner: W,
}

fn main() {
    let s = S { inner: W(vec![1u32, 2]) };
    let c: Vec<u32> = Vec::clone(&s.inner);
    println!("{:?}", c);
}
"#,
    );
    assert_eq!(out, "[1, 2]\n");
}
