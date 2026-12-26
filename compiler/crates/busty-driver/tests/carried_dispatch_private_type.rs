//! A body that **dispatches on a struct it cannot name** crosses, and the type
//! crosses with it without becoming writable.
//!
//! `proc_macro2`'s `TokenStream::extend` is the shape: `self.inner.extend(…)`,
//! where `inner` is `imp::TokenStream` — a struct behind a private module. The
//! body's *reference* to it already crossed, as `*mut opaque:<size>/<align>`,
//! because a pointer's representation is its own; the **value's identity** did
//! not, and a method table is keyed by identity, so the whole body was withheld
//! with "a call to a method of `{struct}`, a type this image cannot spell".
//!
//! The spelling is the one a sealed trait already crosses by: a path whose
//! private segments are `{name}`. Braces cannot appear in an identifier, so the
//! identity is **publishable and unnameable at once** — a dependent dispatches
//! through it and can neither write it, construct one, nor implement anything for
//! it — and two private types of one name in two modules stay two types.
//!
//! Every case is a program: the dependent compiles against a dependency built the
//! way cargo builds one, runs, and is compared with the toolchain's rustc on the
//! bytes it prints.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The reference: the toolchain rustc, which a program using a carried body has to
/// agree with byte for byte.
fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-carried-private-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    run_on(args, None)
}

/// The same on one named backend. `Some("llvm")` is the LLVM text arm, which is a
/// second lowering of the same MIR and the arm a type identity reaching codegen can
/// get wrong in silence.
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

/// Two structs of **one name in two private modules**, each with a method of its
/// own that computes something a wrong dispatch would not.
///
/// This is the whole discriminating shape: a spelling that keyed the method table
/// by layout would answer `{a}::Held` and `{b}::Held` from one row — `take` adds
/// in one and doubles in the other, so both calls printing the same number is what
/// a collision looks like.
const DEP: &str = "\
mod private {
    pub struct Held { pub n: u64 }
    impl Held {
        pub fn take(&mut self, k: u64) { self.n = self.n + k; }
        pub fn value(&self) -> u64 { self.n }
    }
}

mod other {
    pub struct Held { pub n: u64 }
    impl Held {
        pub fn take(&mut self, k: u64) { self.n = self.n * 2 + k; }
        pub fn value(&self) -> u64 { self.n }
    }
}

pub struct Left { inner: private::Held }
pub struct Right { inner: other::Held }

impl Left {
    pub fn new() -> Left { Left { inner: private::Held { n: 0 } } }
    pub fn add<T>(&mut self, k: u64, _tag: T) -> u64 {
        self.inner.take(k);
        self.inner.value()
    }
}

impl Right {
    pub fn new() -> Right { Right { inner: other::Held { n: 1 } } }
    pub fn add<T>(&mut self, k: u64, _tag: T) -> u64 {
        self.inner.take(k);
        self.inner.value()
    }
}
";

fn dependency(dir: &PathBuf, source: &str) -> PathBuf {
    dependency_on(dir, source, None)
}

fn dependency_on(dir: &PathBuf, source: &str, backend: Option<&str>) -> PathBuf {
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

/// The same dependency built by the toolchain's rustc, so a case that compiles
/// under `bustc` can be compared with what rustc prints *for the same program*.
fn rustc_dependency(dir: &PathBuf) -> PathBuf {
    let out = dir.join("rustc-out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(rustc())
        .args(["--crate-name", "dep", "--edition", "2024", "--crate-type", "lib", "--out-dir"])
        .arg(&out)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("rustc runs");
    assert!(built.status.success(), "the dependency builds under rustc:\n{}", String::from_utf8_lossy(&built.stderr));
    out
}

/// Build and run one program against one dependency, returning what it printed.
fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    program_on(dir, out, source, None)
}

fn program_on(dir: &PathBuf, out: &PathBuf, source: &str, backend: Option<&str>) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run_on(&[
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
    ], backend);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The same program under the toolchain's rustc: the bytes an answer is compared with.
fn rustc_program(dir: &PathBuf, out: &PathBuf, source: &str) -> String {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("rustc-app");
    let built = Command::new(rustc())
        .args(["--edition", "2024", "--out-dir"])
        .arg(out)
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

/// The acceptance: a body that dispatches on a private struct carries, the
/// dependent compiles it, and **each of two same-named private types reaches its
/// own method** — which is what a spelling by layout would get wrong, silently.
#[test]
fn a_body_dispatches_on_a_private_type_and_each_its_own() {
    let dir = scratch("dispatch");
    let out = dependency(&dir, DEP);
    // The image publishes the type under the braced path the body spells, and the
    // methods with it: a record naming a path the image does not carry would fail
    // the *whole* side file at the dependent.
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(image.lines().any(|line| line.starts_with("struct\t{private}::Held\t")), "the private type is published under a path no source can write: {image}");
    assert!(image.lines().any(|line| line.starts_with("method\t{private}::Held\ttake\t")), "and so is the method the body dispatches to: {image}");
    assert!(!image.lines().any(|line| line.starts_with("struct\tprivate::Held\t")), "while the module's real name is never published: {image}");
    let body = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(body.contains("methodcall\t"), "the body carries the dispatch: {body}");
    assert!(body.contains("{private}::Held"), "spelled by the path the image published: {body}");

    let source = "fn main() {\n\
             let mut l = dep::Left::new();\n\
             let mut r = dep::Right::new();\n\
             println!(\"{} {}\", dep::Left::add(&mut l, 3u64, 0u8), dep::Right::add(&mut r, 3u64, 0u8));\n\
         }\n";
    let (code, stdout, stderr) = program(&dir, &out, source);
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "3 5\n", "each call reaches its own `take`: adding in one, doubling in the other");
    let reference = rustc_dependency(&dir);
    assert_eq!(stdout, rustc_program(&dir, &reference, source), "which is what rustc prints for the same program");
}

/// The seal, part one: the type cannot be **named** by a dependent, by either the
/// real path or the braced one. A refused program is the proof — the point of the
/// spelling is that it is publishable and unwritable at once.
#[test]
fn a_dependent_cannot_name_the_private_type() {
    let dir = scratch("named");
    let out = dependency(&dir, DEP);
    let (code, _, stderr) = program(&dir, &out, "use dep::private::Held;\nfn main() { let _ = 0u8; }\n");
    assert_ne!(code, Some(0), "a dependent cannot import the private module: {stderr}");
    assert!(stderr.contains("E0432") || stderr.contains("cannot find"), "and is told it does not resolve: {stderr}");
    // The braced spelling the image carries is not a path any source can write:
    // a brace is not an identifier character, so the program does not parse.
    let (code, _, stderr) = program(&dir, &out, "fn main() { let _: dep::{private}::Held; }\n");
    assert_ne!(code, Some(0), "the braced path is not writable source: {stderr}");
}

/// The seal, part two: nothing can be **implemented** for it. A trait impl and an
/// inherent impl both have to name the type, and there is no name to write.
#[test]
fn a_dependent_cannot_implement_anything_for_the_private_type() {
    let dir = scratch("impl");
    let out = dependency(&dir, DEP);
    for (why, source) in [
        ("a trait", "trait Marker { fn mark(&self) -> u64; }\nimpl Marker for dep::private::Held { fn mark(&self) -> u64 { 1 } }\nfn main() { let _ = 0u8; }\n"),
        ("an inherent method", "impl dep::private::Held { fn mark(&self) -> u64 { 1 } }\nfn main() { let _ = 0u8; }\n"),
    ] {
        let (code, _, stderr) = program(&dir, &out, source);
        assert_ne!(code, Some(0), "{why} concrete impl needs a name the image never publishes: {stderr}");
    }
}

/// The same answer on the LLVM text arm: the identity a body dispatches on reaches
/// codegen as a type, and a lowering that agreed with the native one on the *name*
/// and not on the *def* would print a number here rather than refuse.
///
/// The text arm needs an assembler — a child `llc`/`clang`, or the in-process
/// helper a `--features llvm` build carries. Neither is a statement about the
/// module text, so a host without one says out loud that it did not run.
#[test]
fn the_llvm_text_arm_dispatches_on_the_same_private_types() {
    let dir = scratch("llvm");
    let out = dependency_on(&dir, DEP, Some("llvm"));
    let source = "fn main() {\n\
             let mut l = dep::Left::new();\n\
             let mut r = dep::Right::new();\n\
             println!(\"{} {}\", dep::Left::add(&mut l, 3u64, 0u8), dep::Right::add(&mut r, 3u64, 0u8));\n\
         }\n";
    let (code, stdout, stderr) = program_on(&dir, &out, source, Some("llvm"));
    if code != Some(0) && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert_eq!(code, Some(0), "the LLVM text arm builds and runs the program:\n{stderr}");
    assert_eq!(stdout, "3 5\n", "and each call reaches its own `take`, exactly as the native arm does");
}

/// A private type whose **fields** the public surface could not spell is still
/// published, for dispatch only, with each unspellable field carried as its layout.
///
/// The rule the public surface keeps — a field the image cannot name withholds the
/// type — is about a type a dependent *could* have written. A dispatch-only type is
/// unnameable in source, so no dependent can read a field of it, and refusing the
/// record left a body that dispatches on the type with nothing to dispatch through.
/// `proc_macro2`'s `wrapper::TokenStream` is why: it is an **enum**, and a variant's
/// payload inherits the enum's visibility, so no payload is ever "private".
#[test]
fn a_private_type_with_unspellable_fields_is_published_for_dispatch_only() {
    let dir = scratch("unspellable");
    let source = "\
mod private {
    pub struct Held { pub pair: (u64, u64) }
    impl Held {
        pub fn take(&mut self, k: u64) { self.pair = (k, k); }
        pub fn first(&self) -> u64 { self.pair.0 }
    }
}
pub struct Outer { inner: private::Held }
impl Outer {
    pub fn new() -> Outer { Outer { inner: private::Held { pair: (0, 0) } } }
    pub fn fill<T>(&mut self, k: u64, _tag: T) -> u64 { self.inner.take(k); self.inner.first() }
}
";
    let dep_dir = dir.join("unspellable");
    std::fs::create_dir_all(&dep_dir).expect("a directory");
    let out = dep_dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dep_dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dep_dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency still compiles:\n{stderr}");
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    let record = image
        .lines()
        .find(|line| line.starts_with("struct\t{private}::Held\t"))
        .unwrap_or_else(|| panic!("the type the body dispatches on has a record: {image}"));
    assert!(record.contains("opaque:"), "and the unspellable field is carried as its layout: {record}");
    let body = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(body.contains("{private}::Held"), "so the body that dispatches on it carries: {body}");
    assert!(
        !body.lines().any(|line| line.starts_with("withheld\tOuter::fill#")),
        "and it is not withheld: {body}"
    );
}

/// A **generic** private type named by a carried body is one type with one braced
/// path, though its template and each instantiation are distinct defs in the
/// declaring crate. Publishing a record per def leaves two records under one name:
/// the dependent resolves a body's type at one and hangs its method rows off the
/// other, and the carried call finds no method — `proc-macro2`'s `RcVec::make_mut`
/// was the wall.
const GENERIC_DEP: &str = "\
pub struct Token { pub n: u64 }

mod private {
    pub struct Store<T> { pub items: Vec<T> }
    impl<T> Store<T> {
        pub fn add(&mut self, v: T) { self.items.push(v); }
        pub fn count(&self) -> usize { self.items.len() }
    }
}

pub struct Holder { inner: private::Store<Token> }

impl Holder {
    pub fn empty() -> Holder { Holder { inner: private::Store { items: Vec::new() } } }
    pub fn add<I: IntoIterator<Item = Token>>(&mut self, items: I) {
        for item in items { self.inner.add(item); }
    }
    pub fn count(&self) -> usize { self.inner.count() }
}

pub fn concrete() -> usize {
    let mut h = Holder::empty();
    h.add(vec![Token { n: 1 }, Token { n: 2 }]);
    h.count()
}
";

#[test]
fn a_generic_private_type_has_one_record_and_its_methods_resolve() {
    let dir = scratch("generic");
    let out = dependency(&dir, GENERIC_DEP);
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert_eq!(image.lines().filter(|line| line.starts_with("struct\t{Store}\t")).count(), 1, "one record per braced path: {image}");
    let source = "fn main() {\n\
             let mut h = dep::Holder::empty();\n\
             h.add(vec![dep::Token { n: 1 }, dep::Token { n: 2 }, dep::Token { n: 3 }]);\n\
             println!(\"{} {}\", h.count(), dep::concrete());\n\
         }\n";
    let (code, stdout, stderr) = program(&dir, &out, source);
    assert_eq!(code, Some(0), "the dependent instantiates the carried body:\n{stderr}");
    assert_eq!(stdout, "3 2\n");
    let reference = rustc_dependency(&dir);
    assert_eq!(stdout, rustc_program(&dir, &reference, source));
}
