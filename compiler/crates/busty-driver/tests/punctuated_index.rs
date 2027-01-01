//! Indexing `syn`'s `Punctuated<T, P>` stores its elements as a vector of
//! `(T, P)` tuples; `p[i]` must read the tuple's first element through the
//! vector index, not project a tuple field off the vector itself.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-punctuated-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(compiler: &std::path::Path, dir: &PathBuf) {
    let src = dir.join("probe.rs");
    std::fs::write(
        &src,
        r#"
pub struct Punctuated<T, P> {
    inner: Vec<(T, P)>,
}
pub struct Comma;
pub struct Item {
    pub v: u32,
}

impl<T, P> Punctuated<T, P> {
    pub fn new() -> Self {
        Punctuated { inner: Vec::new() }
    }
    pub fn push_value(&mut self, value: T, punct: P) {
        self.inner.push((value, punct));
    }
}
impl<T, P> core::ops::Index<usize> for Punctuated<T, P> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self.inner[i].0
    }
}

fn first(items: &Punctuated<Item, Comma>) -> u32 {
    items[0].v + 1
}

fn main() {
    let mut items = Punctuated::new();
    items.push_value(Item { v: 6 }, Comma);
    println!("{}", first(&items));
}
"#,
    )
    .expect("the program");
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

#[test]
fn indexing_a_punctuated_reads_the_tuple_member() {
    let dir = scratch("bustc");
    build(&bustc(), &dir);
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
    let _ = std::fs::remove_dir_all(&dir);
    let dir = scratch("rustc");
    build(&rustc(), &dir);
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
    let _ = std::fs::remove_dir_all(&dir);
}
