//! A dependency's trait impl crosses as an impl, not only as its methods.
//!
//! The image carried a dependency's trait impls as `trait-method` rows and
//! nothing else, so a dependent could call `s.fmt(f)` and could not answer
//! `A: Into<B>`, `It: Iterator`, `Counter: IntoIterator` or `S: Copy`: an
//! obligation is answered from an **impl row**, and a method row is what an impl
//! supplies, not what it claims. Worse, an impl whose trait arguments were not
//! its own self type was dropped outright, which is every `impl From<A> for B`
//! in the language.
//!
//! These tests are the shapes the distance tree needs: three typenum-sized
//! crates (`quote`, `syn`, `serde_derive`) write `.into()` at 38 sites, `for
//! token in g.stream()` at two, and copy a `Span` in every `push_punct!`. Each
//! test builds the dependency and the dependent with the same compiler and
//! compares the two compilers' programs byte for byte.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-cross-impl-{}-{name}", std::process::id()));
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

/// `impl From<A> for B` in a dependency: `.into()` in the dependent reaches
/// `B::from`, through the blanket `Into` the floor writes and the impl row that
/// satisfies its bound.
#[test]
fn a_dependencys_from_answers_into() {
    agrees_with_rustc(
        r#"
pub struct A(pub u8);
pub struct B(pub u8);

impl From<A> for B {
    fn from(a: A) -> B {
        B(a.0 + 1)
    }
}
"#,
        r#"
use dep::{A, B};

fn main() {
    let a = A(41);
    let b: B = a.into();
    let c = B::from(A(1));
    println!("{} {}", b.0, c.0);
}
"#,
        "from-into",
    );
}

/// The same impl read as a bound rather than as a call: `U: Into<B>` is answered
/// by the impl row, which no method row can do.
#[test]
fn a_from_impl_satisfies_an_into_bound() {
    agrees_with_rustc(
        r#"
pub struct A(pub u8);
pub struct B(pub u8);

impl From<A> for B {
    fn from(a: A) -> B {
        B(a.0 * 2)
    }
}
"#,
        r#"
use dep::{A, B};

fn convert<U: Into<B>>(v: U) -> B {
    v.into()
}

fn main() {
    println!("{}", convert(A(21)).0);
}
"#,
        "into-bound",
    );
}

/// `impl IntoIterator for C` plus `impl Iterator for It`: the `for` loop needs
/// the `IntoIterator` row, the `Iterator` row, and the `Item` binding both
/// declare — the binding is what the loop's element type is.
#[test]
fn a_dependencys_iterator_crosses_with_its_item() {
    agrees_with_rustc(
        r#"
pub struct Counter {
    at: u8,
    stop: u8,
}

pub struct CounterIter {
    at: u8,
    stop: u8,
}

impl IntoIterator for Counter {
    type Item = u8;
    type IntoIter = CounterIter;

    fn into_iter(self) -> CounterIter {
        CounterIter { at: self.at, stop: self.stop }
    }
}

impl Iterator for CounterIter {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.at == self.stop {
            return None;
        }
        self.at += 1;
        Some(self.at)
    }
}

pub fn counter(stop: u8) -> Counter {
    Counter { at: 0, stop }
}
"#,
        r#"
fn main() {
    let mut total = 0u8;
    for v in dep::counter(4) {
        total += v;
    }
    println!("{}", total);
}
"#,
        "iter-item",
    );
}

/// `#[derive(Copy)]` in a dependency: the move rules of the dependent have to
/// see the impl, or a value used twice is `E0382 use of moved value`.
#[test]
fn a_dependencys_copy_crosses() {
    agrees_with_rustc(
        r#"
#[derive(Copy, Clone)]
pub struct Span {
    lo: u32,
    hi: u32,
}

impl Span {
    pub fn new(lo: u32, hi: u32) -> Span {
        Span { lo, hi }
    }

    pub fn width(self) -> u32 {
        self.hi - self.lo
    }
}
"#,
        r#"
use dep::Span;

fn main() {
    let s = Span::new(3, 11);
    let a = s.width();
    let b = s.width();
    println!("{} {}", a, b);
}
"#,
        "copy",
    );
}

/// The refusal the widening must not lose: an impl of `From<A>` answers
/// `A: Into<B>` and nothing else. `C` has no `From<C> for B`, so the bound is
/// unsatisfied and rustc's code is what a reader gets.
#[test]
fn a_from_impl_does_not_answer_another_source() {
    let dir = scratch("wrong-source");
    let (ok, stderr) = build_dep(
        &bustc(),
        &dir,
        r#"
pub struct A(pub u8);
pub struct B(pub u8);
pub struct C(pub u8);

impl From<A> for B {
    fn from(a: A) -> B {
        B(a.0)
    }
}
"#,
    );
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
use dep::{B, C};

fn convert<U: Into<B>>(v: U) -> B {
    v.into()
}

fn main() {
    println!("{}", convert(C(1)).0);
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a program rustc refuses compiled");
    assert!(
        stderr.contains("E0277") && stderr.contains("Into"),
        "the unsatisfied bound is rustc's own code:\n{stderr}"
    );
}

/// The other direction, which the `Copy` record must not blur: a dependency's
/// **own** `trait Copy` is not rustc's. A type it marks with that name is not
/// copyable in a dependent, so a value taken by value twice is `E0382` — the
/// `Copy` gate reads the floor's trait by module, not the bare word.
#[test]
fn a_dependencys_own_copy_trait_does_not_make_its_type_copyable() {
    let dir = scratch("own-copy-trait");
    let (ok, stderr) = build_dep(
        &bustc(),
        &dir,
        r#"
pub trait Copy {}

pub struct S {
    v: u32,
}

impl Copy for S {}

impl S {
    pub fn new(v: u32) -> S {
        S { v }
    }

    pub fn width(self) -> u32 {
        self.v
    }
}
"#,
    );
    assert!(ok, "the dependency did not build:\n{stderr}");
    let out = build_user(
        &bustc(),
        &dir,
        r#"
use dep::S;

fn main() {
    let s = S::new(5);
    let a = s.width();
    let b = s.width();
    println!("{} {}", a, b);
}
"#,
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "a program rustc refuses compiled");
    assert!(stderr.contains("E0382"), "the move is rustc's own code:\n{stderr}");
}

/// A dependency's `impl FromStr` answers `parse`, and not the integer parse
/// beside it.
///
/// The impl's one method is `fn from_str(s: &str) -> Result<Self, Self::Err>`, so
/// its `trait-method` row names `Result` — and `Result` was a spelling the image
/// did not have. The row was dropped whole, the impl reached the dependent as no
/// impl at all, and `"42".parse::<Num>()` silently resolved to the **integer**
/// parse: `E0308 expected Num, found i32`, which is a wrong resolution rather
/// than a refusal. This is the shape `proc-macro2`'s `TokenStream: FromStr` and
/// every dependency's `impl FromStr` take.
#[test]
fn a_dependencys_from_str_answers_parse() {
    agrees_with_rustc(
        r#"
pub struct Num(pub u8);

impl core::str::FromStr for Num {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "x" {
            return Err(String::from("bad"));
        }
        Ok(Num(7))
    }
}
"#,
        r#"
use dep::Num;

fn main() {
    let n = "42".parse::<Num>().unwrap();
    println!("{}", n.0);
    match "x".parse::<Num>() {
        Ok(v) => println!("ok {}", v.0),
        Err(m) => println!("err {}", m),
    }
}
"#,
        "from-str",
    );
}

/// A `Result` returned by a dependency is the type the dependency laid out.
///
/// The writer spells it `Result<A, B>` and the reader instantiates the floor's
/// `Result` at those two arguments once the floor's own declaration has
/// parameters. Instantiating it before that answers the **template**, whose
/// layout is nothing like the instantiation's — the spelling that compiled a
/// program and then segfaulted it (bustc exit 139 against rustc's `ok 4 / err
/// 7`), which is a crash and not the refusal this build owes a shape it cannot
/// do.
#[test]
fn a_result_crosses_a_crate_boundary() {
    agrees_with_rustc(
        r#"
pub struct Num(pub u8);

pub fn parse(s: &str) -> Result<Num, String> {
    if s == "x" {
        return Err(String::from("bad"));
    }
    Ok(Num(7))
}
"#,
        r#"
fn main() {
    let n = dep::parse("42").unwrap();
    println!("ok {}", n.0);
    match dep::parse("x") {
        Ok(n) => println!("ok {}", n.0),
        Err(m) => println!("err {}", m),
    }
}
"#,
        "result-boundary",
    );
}

/// A dependency's generic body over `IntoIterator` instantiated on an array:
/// its `IntoIter` is the shipped `core::array::IntoIter`, and the dependent
/// emits that type's `Iterator::next` instantiation at the concrete length.
#[test]
fn an_arrays_into_iter_crosses_a_generic_body() {
    agrees_with_rustc(
        r#"
pub fn count<I: IntoIterator<Item = u8>>(it: I) -> usize {
    it.into_iter().count()
}
"#,
        r#"
fn main() {
    println!("{}", dep::count([1u8, 2, 3]));
}
"#,
        "array-into-iter",
    );
}
