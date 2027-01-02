//! A dependent indexes a type named `Punctuated` through the crate's own
//! `Index` impl: the `match &self.last` arm reads the trailing element, and the
//! `checked_add` inside the generic body is carried across the crate boundary.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-carried-punctuated-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(
        &file,
        r#"
pub struct Comma;
pub struct Punctuated<T, P> {
    inner: Vec<(T, P)>,
    last: Option<Box<T>>,
}
impl<T, P> Punctuated<T, P> {
    pub fn new() -> Self {
        Punctuated { inner: Vec::new(), last: None }
    }
    pub fn len(&self) -> usize {
        self.inner.len() + if self.last.is_some() { 1 } else { 0 }
    }
    pub fn push_value(&mut self, value: T) {
        self.last = Some(Box::new(value));
    }
    pub fn push_punct(&mut self, punctuation: P) {
        if self.last.is_some() {
            let last = self.last.take().unwrap();
            self.inner.push((*last, punctuation));
        }
    }
}
impl<T, P> core::ops::Index<usize> for Punctuated<T, P> {
    type Output = T;
    fn index(&self, index: usize) -> &Self::Output {
        if index.checked_add(1) == Some(self.len()) {
            match &self.last {
                Some(t) => t,
                None => &self.inner[index].0,
            }
        } else {
            &self.inner[index].0
        }
    }
}
"#,
    )
    .expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_dependent_indexes_punctuated_through_its_impl() {
    let dir = scratch();
    let (built, stderr) = build_dep(&bustc(), &dir);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let mut p: dep::Punctuated<u32, dep::Comma> = dep::Punctuated::new();
    p.push_value(7);
    println!("{}", p[0]);
    p.push_punct(dep::Comma);
    p.push_value(3);
    println!("{} {}", p[0], p[1]);
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "a Punctuated index through its own impl must compile; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n7 3\n");
}
