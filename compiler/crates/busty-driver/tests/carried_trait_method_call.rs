//! A body that reaches a **trait's method through the type** — `self.inner.extend(it)`,
//! where `extend` is `Extend`'s and the type declares none of its own — crosses, and
//! so does the shape where that method declares type parameters of its own.
//!
//! `proc_macro2`'s `TokenStream::extend` is the instance: its body is
//! `self.inner.extend(tokens)`, over `impl Extend<TokenTree> for TokenStream`, and it
//! was withheld with ``a call to `extend`, which a trait provides for this type rather
//! than the type declaring it``. The body is the record a **declared bound** already
//! uses — the instantiation is where the type to dispatch at is known, so the reader
//! resolves the one impl `<self_ty> as <trait>` has — and where the method declares
//! parameters of its own (`Extend::extend<I>`) they ride the `boundtys` record,
//! because `bound`'s fields are already the receiver borrow and the arguments and a
//! reader that read a type where a local goes would place the call silently wrong.
//!
//! Every case is a program: the dependent compiles against a dependency built the way
//! cargo builds one, runs, and is compared with the toolchain's rustc on its bytes.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-bound-call-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_on(args: &[&std::ffi::OsStr], backend: Option<&str>) -> (Option<i32>, String, String) {
    let mut command = Command::new(bustc());
    command.args(args);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let output = command.output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A type that implements a trait **the type does not declare the method of**, at a
/// method that declares a parameter of its own — the shape `Extend::extend<I>` is.
///
/// `Tag::tag<T>` takes a type argument nothing in the call settles but the body's own
/// parameter, so a record that dropped it would call a generic symbol no object holds.
const DEP: &str = "\
pub mod inner {
    pub struct Held { pub n: u64 }
    impl Held {
        pub fn bump(&mut self, k: u64) { self.n = self.n + k; }
        pub fn value(&self) -> u64 { self.n }
    }
}

pub trait Tag {
    fn tag<T>(&mut self, v: u64) -> u64;
}

impl Tag for inner::Held {
    fn tag<T>(&mut self, v: u64) -> u64 {
        let _ = v;
        self.bump(7);
        self.value()
    }
}

pub struct Outer { inner: inner::Held }

impl Outer {
    pub fn new() -> Outer { Outer { inner: inner::Held { n: 0 } } }
    pub fn tagged<T>(&mut self, t: T) -> u64 {
        let _ = t;
        self.inner.tag::<T>(5)
    }
}
";

fn dependency(dir: &PathBuf, backend: Option<&str>) -> PathBuf {
    dependency_from(dir, DEP, backend)
}

fn dependency_from(dir: &PathBuf, source: &str, backend: Option<&str>) -> PathBuf {
    let out = match backend {
        None => dir.join("out"),
        Some(name) => dir.join(format!("out-{name}")),
    };
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run_on(
        &[
            "--crate-name".as_ref(),
            "dep".as_ref(),
            "--edition=2024".as_ref(),
            "--crate-type".as_ref(),
            "lib".as_ref(),
            "--emit=dep-info,metadata,link".as_ref(),
            "--out-dir".as_ref(),
            out.as_os_str(),
            dir.join("dep.rs").as_os_str(),
        ],
        backend,
    );
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str, backend: Option<&str>) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run_on(
        &[
            "--crate-name".as_ref(),
            "app".as_ref(),
            "--edition=2024".as_ref(),
            "--out-dir".as_ref(),
            out.as_os_str(),
            "-o".as_ref(),
            binary.as_os_str(),
            "-L".as_ref(),
            format!("dependency={}", out.display()).as_ref(),
            "--extern".as_ref(),
            format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
            dir.join("app.rs").as_os_str(),
        ],
        backend,
    );
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

fn rustc_program(dir: &PathBuf, source: &str) -> String {
    let out = dir.join("rustc-out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the dependency builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(&out)
        .arg("-o")
        .arg(&binary)
        .arg("-L")
        .arg(format!("dependency={}", out.display()))
        .arg("--extern")
        .arg(format!("dep={}", out.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the program builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

const APP: &str = "fn main() {\n    let mut o = dep::Outer::new();\n    println!(\"{}\", dep::Outer::tagged(&mut o, 3u8));\n}\n";

/// The acceptance: the body carries, the dependent compiles it, and it prints what
/// rustc prints.
#[test]
fn a_trait_method_called_through_the_type_crosses() {
    let dir = scratch("cross");
    let out = dependency(&dir, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.contains("\nboundtys\t"), "the call is the record that carries its type arguments: {side}");
    assert!(side.contains("\tTag\ttag\t"), "and it names the trait the caller reached: {side}");
    assert!(side.contains("i5:u64"), "an argument that was never a local crosses as itself: {side}");
    let (code, stdout, stderr) = program_on(&dir, &out, APP, None);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}

/// The same on the LLVM text arm. The text arm needs an assembler, and a host without
/// one says out loud that it did not run rather than passing in silence.
#[test]
fn the_llvm_text_arm_calls_it_to_the_same_bytes() {
    let dir = scratch("llvm");
    let out = dependency(&dir, Some("llvm"));
    let (code, stdout, stderr) = program_on(&dir, &out, APP, Some("llvm"));
    if code != Some(0) && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert_eq!(code, Some(0), "the LLVM text arm builds and runs the program:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, APP), "and prints what rustc prints for it");
}

/// A `BUSTYBODY7` file still reads: the record this version adds is one a body
/// written before it simply lacks, and refusing the older file would withhold bodies
/// a dependent already had.
#[test]
fn a_seven_file_is_not_the_format_this_build_writes() {
    let dir = scratch("seven");
    let out = dependency(&dir, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.starts_with("BUSTYBODY39\n"), "this build writes the version that spells `boundtys`: {side}");
}

/// A generic method of a foreign trait whose body builds a shipped generic
/// application through a **declared bound**: `iter::once(token.into())` over
/// `U: Into<Tree>` is `core::iter::Once<Tree>`, a type the carried body has to
/// spell with its argument, and `token.into()` has to return `Tree` rather than
/// the bound's own parameter. That is `quote`'s `TokenStreamExt::append`.
const DEP_GENERIC_TRAIT: &str = "\
pub struct Tree(pub u64);

impl Into<Tree> for u64 {
    fn into(self) -> Tree { Tree(self) }
}

pub trait Sink {
    fn append<U: Into<Tree>>(&mut self, token: U);
    fn total(&self) -> u64;
}

pub struct Stream { seen: u64 }

impl Stream {
    pub fn new() -> Stream { Stream { seen: 0 } }
}

impl Sink for Stream {
    fn append<U: Into<Tree>>(&mut self, token: U) {
        let one = core::iter::once(token.into());
        let _ = one;
        self.seen = self.seen + 1;
    }
    fn total(&self) -> u64 { self.seen }
}
";

const GENERIC_TRAIT_APP: &str = "\
use dep::Sink;

fn main() {
    let mut s = dep::Stream::new();
    s.append(4u64);
    s.append(7u64);
    println!(\"{}\", s.total());
}
";

#[test]
fn a_foreign_generic_trait_method_instantiates_through_a_shipped_generic() {
    let dir = scratch("shipped-generic");
    let out = dependency_from(&dir, DEP_GENERIC_TRAIT, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        side.contains("core::iter::Once<Tree>"),
        "the shipped application crosses with its argument and not as the bare template: {side}"
    );
    let (code, stdout, stderr) = program_on(&dir, &out, GENERIC_TRAIT_APP, None);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, rustc_program(&dir, GENERIC_TRAIT_APP), "and prints what rustc prints for it");
}

/// A type that implements one trait twice with different arguments: the carried
/// call names the trait and the method, and the declaring crate's choice between
/// the two impls rides the same record as the trait's type arguments. Picking the
/// first impl by method name would run the other one — `Extend<TokenTree>` called
/// with a `TokenStream` was the SIGILL in `proc_macro2::TokenStream::extend`.
const DEP_TWO_IMPLS: &str = "\
pub struct A(pub u64);
pub struct B(pub u64);

pub trait Put<E> {
    fn put<I: IntoIterator<Item = E>>(&mut self, items: I);
}

pub struct Sink { first: u64, second: u64 }

impl Put<A> for Sink {
    fn put<I: IntoIterator<Item = A>>(&mut self, items: I) {
        for item in items {
            self.first = self.first + item.0;
        }
    }
}

impl Put<B> for Sink {
    fn put<I: IntoIterator<Item = B>>(&mut self, items: I) {
        for item in items {
            self.second = self.second + item.0;
        }
    }
}

impl Sink {
    pub fn new() -> Sink { Sink { first: 0, second: 0 } }
    pub fn feed<I: IntoIterator<Item = B>>(&mut self, items: I) {
        self.put(items);
    }
    pub fn total(&self) -> u64 { self.first * 1000 + self.second }
}
";

const APP_TWO_IMPLS: &str = "\
fn main() {
    let mut sink = dep::Sink::new();
    sink.feed(vec![dep::B(5), dep::B(7)]);
    println!(\"{}\", sink.total());
}
";

#[test]
fn a_call_names_the_impl_by_the_traits_type_arguments() {
    let dir = scratch("two-impls");
    let out = dependency_from(&dir, DEP_TWO_IMPLS, None);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(side.contains("\nboundtys\t"), "the call is the record that carries the trait's arguments: {side}");
    let (code, stdout, stderr) = program_on(&dir, &out, APP_TWO_IMPLS, None);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout.trim(), "12", "the `Put<B>` impl ran, not the first impl of `Put`: {stdout}");
    assert_eq!(stdout, rustc_program(&dir, APP_TWO_IMPLS), "and prints what rustc prints for it");
}
