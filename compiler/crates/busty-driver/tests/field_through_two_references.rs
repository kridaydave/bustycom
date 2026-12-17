//! A field read through two references, on both backends.
//!
//! The module's named-type walk knew a box's and a captured address's pointee, but
//! not a written `&T`'s: a body whose only sight of `S` was a `&&S` parameter has
//! no local of `S`, so `%adtS` was never written into the module and every
//! `getelementptr` index over it had a stride of zero. `(**p).b` answered `S`'s
//! first field for every field named, and the shape needs two dereferences off a
//! *parameter*, which no corpus row carried. The element arm had the same hole one
//! step along: a tuple element's members are written inline, and the adt inside one
//! was named nowhere else either, so `(*t).0.b` on a `t: &(S, u8)` read `S`'s first
//! field too.
//!
//! The test asserts the program's own output on both backends, because the wrong
//! answer was a right-looking number: a projection list and a member index that
//! were both correct in the encoder still printed field zero.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-two-references-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const PROGRAM: &str = r#"struct S {
    a: i32,
    b: i32,
    c: i32,
}

fn first(p: &&S) -> i32 {
    (**p).a
}
fn middle(p: &&S) -> i32 {
    (**p).b
}
fn last(p: &&S) -> i32 {
    (**p).c
}
fn deepest(p: &&&S) -> i32 {
    (***p).c
}
fn nested(p: &&Outer) -> u64 {
    (**p).inner.y
}

struct Inner {
    x: u64,
    y: u64,
}
struct Outer {
    head: u8,
    inner: Inner,
    tail: u16,
}

fn tuple_field(t: &(S, u8)) -> i32 {
    (*t).0.b
}

fn main() {
    let s = S { a: 1, b: 2, c: 3 };
    let r = &s;
    let rr = &r;
    let rrr = &rr;
    println!("{} {} {}", first(rr), middle(rr), last(rr));
    println!("{}", deepest(rrr));

    let local = S { a: 11, b: 12, c: 13 };
    let one = &local;
    let two: &&S = &one;
    println!("{} {} {}", (**two).a, (**two).b, (**two).c);

    let o = Outer { head: 4, inner: Inner { x: 5, y: 6 }, tail: 7 };
    let or = &o;
    let orr = &or;
    println!("{} {} {}", (**orr).head, nested(orr), (**orr).tail);

    let pair = (S { a: 21, b: 22, c: 23 }, 9u8);
    println!("{} {}", tuple_field(&pair), pair.1);
    println!("{}", pair.0.c);
}
"#;

const EXPECTED: &str = "1 2 3\n3\n11 12 13\n4 6 7\n22 9\n23\n";

fn build(dir: &std::path::Path, backend: Option<&str>) -> (bool, String) {
    let file = dir.join("main.rs");
    std::fs::write(&file, PROGRAM).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let built = command.output().expect("bustc runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned())
}

fn run(dir: &std::path::Path) -> String {
    let ran = Command::new(dir.join("out").join("probe")).output().expect("the program runs");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_field_two_references_deep_reads_the_field_its_pattern_names() {
    let dir = scratch("native");
    let (ok, stderr) = build(&dir, None);
    assert!(ok, "the native backend refused the program:\n{stderr}");
    assert_eq!(run(&dir), EXPECTED, "the native backend printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_llvm_text_arm_reads_the_same_fields() {
    let dir = scratch("llvm");
    let (ok, stderr) = build(&dir, Some("llvm"));
    // The text arm needs an assembler — a child `llc`/`clang`, or the in-process
    // helper this build was not compiled with. Neither is a statement about the
    // module text, so this test says out loud that it did not run.
    if !ok && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert!(ok, "the LLVM text arm refused the program:\n{stderr}");
    assert_eq!(run(&dir), EXPECTED, "the LLVM text arm printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same read where the pointee is a *generic instantiation*: `&&Pair<i64>`.
///
/// `&T` goes through one function, `busty_resolve::referenced`, and it answered a
/// reference-valued argument two ways — the written `&&Pair<i64>` as the thin `RefTo`
/// row it is, and `&(&value)` as `PrimRef` over an `ElemTy::RefTo` row, because the
/// value's own type had already settled to a generic application. Two spellings of
/// one word, and no arm decided the pair, so the call refused `E0308 expected
/// &&Pair, found &{ref}` on a program rustc runs.
const GENERIC: &str = r#"struct Pair<T> {
    first: T,
    second: T,
}

struct Inner {
    x: u64,
}

fn second(p: &&Pair<i64>) -> i64 {
    (**p).second
}

fn first_of_inner(p: &&Pair<Inner>) -> u64 {
    (**p).first.x
}

fn main() {
    let g = Pair { first: 10i64, second: 20i64 };
    let r = &g;
    let rr = &r;
    println!("{}", second(rr));

    let h = Pair { first: Inner { x: 11 }, second: Inner { x: 21 } };
    let hr = &h;
    let hrr = &hr;
    println!("{}", first_of_inner(hrr));
}
"#;

const GENERIC_EXPECTED: &str = "20\n11\n";

fn build_generic(dir: &std::path::Path, backend: Option<&str>) -> (bool, String) {
    let file = dir.join("main.rs");
    std::fs::write(&file, GENERIC).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let built = command.output().expect("bustc runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned())
}

#[test]
fn a_field_two_references_behind_a_generic_reads_the_field_its_pattern_names() {
    let dir = scratch("generic-native");
    let (ok, stderr) = build_generic(&dir, None);
    assert!(ok, "the native backend refused the program:\n{stderr}");
    assert_eq!(run(&dir), GENERIC_EXPECTED, "the native backend printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_llvm_text_arm_reads_the_generic_fields() {
    let dir = scratch("generic-llvm");
    let (ok, stderr) = build_generic(&dir, Some("llvm"));
    if !ok && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert!(ok, "the LLVM text arm refused the program:\n{stderr}");
    assert_eq!(run(&dir), GENERIC_EXPECTED, "the LLVM text arm printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same read off a **binding** rather than a parameter, which was an internal
/// error rather than a refusal until #1303 settled a reference row monomorphisation
/// left open.
///
/// A local `&&T` is `PrimRef` over an `ElemTy::RefTo` row, and when `T` was a generic
/// instantiation that row still held the application at codegen, so the encoder met a
/// dereference it had no type for: `BUSTY001 code generation for def N is not possible
/// in this build: a dereference of a &{struct}`. A refusal is a statement about what
/// the build does not do; a `BUSTY001` is the build saying it broke, on a program rustc
/// runs. This test is the corpus case's compiler-lane twin, and it asserts values so a
/// settle that reached only the scalar instantiation cannot pass it.
const LOCAL_GENERIC: &str = r#"struct Pair<T> {
    first: T,
    second: T,
}

struct Inner {
    x: u64,
}

fn main() {
    let g = Pair { first: 10i64, second: 20i64 };
    let r = &g;
    let rr = &r;
    println!("{} {}", (**rr).first, (**rr).second);

    let h = Pair { first: Inner { x: 11 }, second: Inner { x: 21 } };
    let hr = &h;
    let hrr = &hr;
    println!("{} {}", (**hrr).first.x, (**hrr).second.x);
}
"#;

const LOCAL_GENERIC_EXPECTED: &str = "10 20\n11 21\n";

fn build_local(dir: &std::path::Path, backend: Option<&str>) -> (bool, String) {
    let file = dir.join("main.rs");
    std::fs::write(&file, LOCAL_GENERIC).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let built = command.output().expect("bustc runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned())
}

#[test]
fn a_local_reference_to_a_reference_of_a_generic_reads_its_fields() {
    let dir = scratch("local-generic-native");
    let (ok, stderr) = build_local(&dir, None);
    assert!(ok, "the native backend did not compile the program:\n{stderr}");
    assert!(!stderr.contains("BUSTY001"), "the build broke rather than answering:\n{stderr}");
    assert_eq!(run(&dir), LOCAL_GENERIC_EXPECTED, "the native backend printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_llvm_text_arm_reads_a_local_generic_binding() {
    let dir = scratch("local-generic-llvm");
    let (ok, stderr) = build_local(&dir, Some("llvm"));
    if !ok && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert!(ok, "the LLVM text arm did not compile the program:\n{stderr}");
    assert_eq!(run(&dir), LOCAL_GENERIC_EXPECTED, "the LLVM text arm printed the wrong fields");
    let _ = std::fs::remove_dir_all(&dir);
}
