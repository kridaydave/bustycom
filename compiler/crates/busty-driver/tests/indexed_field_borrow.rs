//! A borrow of a field of an indexed element (`&self.inner[i].0`) names the
//! element's own storage, including an element that is a copy. A generic
//! `match &self.last { Some(t) => t, None => &self.inner[i].0 }` reads the
//! `last` arm when it is set instead of falling through to an empty `inner`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-indexed-field-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(compiler: &std::path::Path, dir: &PathBuf, source: &str) {
    let src = dir.join("probe.rs");
    std::fs::write(&src, source).expect("the program");
    let out = Command::new(compiler)
        .args(["--edition=2021", "-o"])
        .arg(dir.join("probe"))
        .arg(&src)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "`{}` refused the program:\n{}",
        compiler.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn run_and_check(compiler: &std::path::Path, name: &str, source: &str, expected: &str) {
    let dir = scratch(name);
    build(compiler, &dir, source);
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), expected);
    let _ = std::fs::remove_dir_all(&dir);
}

const GENERIC_LAST: &str = r#"
pub struct Punctuated<T> {
    inner: Vec<(T,)>,
    last: Option<T>,
}
impl<T> Punctuated<T> {
    fn index(&self, i: usize) -> &T {
        match &self.last {
            Some(t) => t,
            None => &self.inner[i].0,
        }
    }
}
fn main() {
    let empty = Punctuated { inner: Vec::new(), last: Some(7u32) };
    println!("{}", empty.index(0));
    let full = Punctuated { inner: vec![(3u32,)], last: None };
    println!("{}", full.index(0));
}
"#;

const COPY_ELEMENT_FIELD: &str = r#"
struct S {
    inner: Vec<(u32,)>,
}
impl S {
    fn get(&self, i: usize) -> &u32 {
        &self.inner[i].0
    }
}
fn main() {
    let s = S { inner: vec![(9,)] };
    println!("{}", s.get(0));
}
"#;

#[test]
fn match_over_last_reads_the_last_arm() {
    run_and_check(&bustc(), "bustc-last", GENERIC_LAST, "7\n3\n");
    run_and_check(&rustc(), "rustc-last", GENERIC_LAST, "7\n3\n");
}

#[test]
fn borrow_of_a_copy_element_field() {
    run_and_check(&bustc(), "bustc-field", COPY_ELEMENT_FIELD, "9\n");
    run_and_check(&rustc(), "rustc-field", COPY_ELEMENT_FIELD, "9\n");
}
