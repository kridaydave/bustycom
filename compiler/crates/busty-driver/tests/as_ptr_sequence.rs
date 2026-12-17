//! `as_ptr` where the receiver is a `&str`, a `Vec<T>` or a `String`: the address
//! of the sequence's first element, which is the same data word a slice's fat
//! pointer holds.
//!
//! A `&str` is two words — a pointer to its bytes and their count — and a vector
//! is three, the buffer first. So each of these `as_ptr` answers the word the
//! sequence already owns, and the tests below are about the *address*, not the
//! compilation: a subslice's pointer is the base plus the cut, a vector's element
//! stride is the element's width, a byte read through the pointer is the byte the
//! text holds, and a write through `Vec::as_mut_ptr` lands in the buffer the
//! vector then indexes. Every program is built twice and its stdout compared with
//! rustc's, so a pointer that named a copy would print a different offset.
//!
//! The wall these close is anyhow 1.0.105's `src/ensure.rs:71:19`, where
//! `ptr::copy_nonoverlapping(s.as_ptr(), …)` over a `&str` parameter was refused
//! as `E0599 no method named as_ptr found for &str`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-as-ptr-sequence-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program, and hand back the compiler's result and the binary's path.
fn build(compiler: &Path, source: &str, name: &str) -> (std::process::Output, PathBuf) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (built, out.join("probe"))
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let (built, binary) = build(compiler, source, name);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(&binary).output().expect("the program runs");
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout this build prints for one program, which rustc must print too.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// A `&str`'s address is its bytes': a cut is the base plus the cut, and the
/// byte behind the pointer is the text's first.
#[test]
fn a_string_slice_addresses_its_own_bytes() {
    let out = same_as_rustc(
        r#"
fn main() {
    let s = "hello world";
    let tail = &s[6..];
    println!("{}", tail.as_ptr() as usize - s.as_ptr() as usize);
    println!("{}", s.as_ptr() == s.as_bytes().as_ptr());
    println!("{}", unsafe { *s.as_ptr() });
}
"#,
        "str",
    );
    assert_eq!(out, "6\ntrue\n104\n", "a `&str`'s pointer did not name its first byte");
}

/// A call's answer is the same two words: `tag()` is `&'static str`, and the
/// pointer it hands out is the literal's own buffer, not a fresh one.
#[test]
fn a_returned_string_slice_addresses_the_literal_it_names() {
    let out = same_as_rustc(
        r#"
fn tag() -> &'static str {
    "tag"
}

fn main() {
    println!("{}", tag().as_ptr() as usize == tag().as_ptr() as usize);
    let t = tag();
    println!("{}", t.as_ptr() as usize - tag().as_ptr() as usize);
    println!("{}", unsafe { *t.as_ptr().add(2) });
}
"#,
        "returned",
    );
    assert_eq!(out, "true\n0\n103\n");
}

/// A vector's address is its buffer: elements sit at their own width, and a
/// write through `as_mut_ptr` lands where the vector then reads.
#[test]
fn a_vector_addresses_its_buffer() {
    let out = same_as_rustc(
        r#"
use std::ptr;

fn main() {
    let mut v: Vec<u32> = Vec::new();
    v.push(7);
    v.push(9);
    v.push(11);
    println!("{}", unsafe { *v.as_ptr() });
    println!("{}", unsafe { *v.as_ptr().add(2) });
    println!("{}", unsafe { v.as_ptr().add(1) as usize - v.as_ptr() as usize });
    println!("{}", v.as_ptr() as usize % 4);
    unsafe { ptr::write(v.as_mut_ptr(), 42) };
    println!("{}", v[0]);
}
"#,
        "vector",
    );
    assert_eq!(out, "7\n11\n4\n0\n42\n", "a `Vec<u32>`'s pointer did not name its buffer");
}

/// A `String`'s address is its bytes', word for word as its `as_bytes()` slice's.
#[test]
fn a_string_addresses_its_bytes() {
    let out = same_as_rustc(
        r#"
fn main() {
    let t = String::from("bytes");
    println!("{}", t.as_ptr() as usize == t.as_bytes().as_ptr() as usize);
    println!("{}", unsafe { *t.as_ptr() });
    println!("{}", unsafe { *t.as_ptr().add(1) });
}
"#,
        "string",
    );
    assert_eq!(out, "true\n98\n121\n");
}

/// An `as_ptr` on something that is neither a sequence nor a pointer is still the
/// method that does not exist: a scalar's reference has none, and the answer must
/// be a refusal rather than an address of the scalar.
#[test]
fn a_scalars_reference_has_no_as_ptr() {
    let source = r#"
fn main() {
    let n = 1u8;
    let r = &n;
    println!("{}", r.as_ptr() as usize);
}
"#;
    let (built, _) = build(&bustc(), source, "refused");
    assert!(!built.status.success(), "a `&u8` was given an `as_ptr`");
    let message = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(message.contains("as_ptr"), "the refusal does not name `as_ptr`:\n{message}");
}

/// A sequence *behind a reference*: rustc autoderefs the receiver, so
/// `v.as_ptr()` with `v: &Vec<u32>` answers the block's first word. Without the
/// deref the address would be the slot holding the reference, and the stride
/// line below is what tells the two apart — a pointer into the reference itself
/// cannot read 10 and 30 four bytes apart.
#[test]
fn a_borrowed_vector_addresses_the_vectors_own_block() {
    let out = same_as_rustc(
        r#"
fn first_and_last(v: &Vec<u32>) -> usize {
    let p = v.as_ptr();
    unsafe { (*p as usize) + (*p.add(2) as usize) }
}

fn overwrite(v: &mut Vec<u8>) {
    let p = v.as_mut_ptr();
    unsafe { *p.add(1) = 7 };
}

fn main() {
    let w: Vec<u32> = vec![10, 20, 30];
    println!("{}", first_and_last(&w));
    println!("{}", unsafe { w.as_ptr().add(1) as usize - w.as_ptr() as usize });
    let mut v: Vec<u8> = vec![1, 2, 3];
    overwrite(&mut v);
    println!("{}", v[1]);
}
"#,
        "borrowed-vector",
    );
    assert_eq!(out, "40\n4\n7\n", "a `&Vec<u32>`'s pointer did not name the vector's block");
}

/// The same deref on the other two sequences this build can put behind a
/// reference: a `&String` answers its bytes, and a `&&str` the bytes of what it
/// points at.
#[test]
fn a_borrowed_string_and_str_address_their_bytes() {
    let out = same_as_rustc(
        r#"
fn byte_at(s: &String, i: usize) -> u8 {
    unsafe { *s.as_ptr().add(i) }
}

fn first_of_inner(s: &&str) -> u8 {
    unsafe { *s.as_ptr().add(1) }
}

fn main() {
    let t = String::from("abc");
    println!("{}", byte_at(&t, 2));
    println!("{}", byte_at(&t, 0));
    println!("{}", first_of_inner(&"xyz"));
    println!("{}", t.as_ptr() as usize == t.as_bytes().as_ptr() as usize);
}
"#,
        "borrowed-text",
    );
    assert_eq!(out, "99\n97\n121\ntrue\n", "a `&String` or a `&&str` answered something but its bytes");
}
