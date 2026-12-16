//! `&T` where a `*const T` is wanted, and `&mut T` where a `*mut T` is: rustc's
//! reference-to-raw-pointer coercion.
//!
//! A reference is one word and so is a raw pointer, so the conversion is a retype
//! and nothing has to be built. The shape that refused here was the value at a
//! binding — `read(&n)` compiled and `let r: &u8 = &n; read(r)` did not — and the
//! shape proc-macro2 writes is one step further out: `ptr::read(&nodrop.inner)`
//! inside `fn read<T>(src: *const T)`, where the callee's `T` is still open and
//! the argument has no declared type to meet. So the tests below are about the
//! position as much as the conversion, and about the pointee *unifying* with the
//! pointer's element rather than comparing equal to it.
//!
//! The refusal beside them is the direction the coercion must never widen into: a
//! shared borrow where a `*mut T` is wanted would give the callee write access to
//! a borrow that promised none. And the coercion looks at the reference it is
//! given, never through it, so a `&String` into a `*const u8` stays refused.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-raw-ptr-ref-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` as a program and run it, answering the build's stderr and the
/// program's stdout.
fn run(source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{name}: this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (stderr, stdout)
}

/// The program was refused, and this is what the compiler said.
fn refuse(source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{name}: a program this build refuses compiled");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// The argument position, with the borrow written at the call *and* at a binding:
/// both are the position's coercion, and the value read through the pointer is the
/// value the borrow named.
#[test]
fn a_reference_reaches_a_raw_pointer_parameter() {
    let source = r#"
fn read(p: *const u8) -> u8 {
    unsafe { *p }
}

fn main() {
    let n: u8 = 3;
    let r: &u8 = &n;
    println!("{} {}", read(&n), read(r));
}
"#;
    let (_, stdout) = run(source, "argument");
    assert_eq!(stdout, "3 3\n");
}

/// A callee whose pointee is still open: `*const {generic}` meets whatever the
/// reference names, which is rustc's inference at the position. Without the
/// unified element this is the `E0308 expected *const {generic}, found &i32` that
/// proc-macro2's `fallback.rs` stops on.
#[test]
fn an_open_pointee_settles_on_what_the_reference_names() {
    let source = r#"
fn first_of<T>(p: *const T) -> *const T {
    p
}

fn main() {
    let n: i32 = 5;
    let p = first_of(&n);
    let v: Vec<u8> = vec![4, 5, 6];
    let q = first_of(&v);
    println!("{} {}", unsafe { *p }, unsafe { (*q).len() });
}
"#;
    let (_, stdout) = run(source, "open-pointee");
    assert_eq!(stdout, "5 3\n");
}

/// The mutable twin, both directions that are legal: `&mut T` into `*mut T`, and
/// `&mut T` into `*const T`. The write through the mutable one is visible in the
/// borrow it came from, so the retype is the same address rather than a copy.
#[test]
fn the_mutable_twin_reads_and_writes_the_same_place() {
    let source = r#"
fn read(p: *const u8) -> u8 {
    unsafe { *p }
}

fn bump(p: *mut u8) {
    unsafe { *p = *p + 1 }
}

fn main() {
    let mut n: u8 = 9;
    let shared = read(&mut n);
    bump(&mut n);
    let r: &mut u8 = &mut n;
    bump(r);
    println!("{} {}", shared, read(&n));
}
"#;
    let (_, stdout) = run(source, "mutable-twin");
    assert_eq!(stdout, "9 11\n");
}

/// Every position a value is written in, because a coercion is a conversion *and*
/// a set of positions: an annotation from a binding and from a borrow, an
/// assignment, a struct field, a tuple element, an array element, a match arm, a
/// block tail, a body's tail and a `return`.
#[test]
fn every_position_a_value_is_written_in() {
    let source = r#"
struct Holder {
    field: *const u8,
}

fn tail(x: &u8) -> *const u8 {
    x
}

fn early(x: &u8) -> *const u8 {
    return x;
}

fn main() {
    let n: u8 = 3;
    let r: &u8 = &n;
    let a: *const u8 = r;
    let b: *const u8 = &n;
    let mut c: *const u8 = &n;
    c = r;
    let h = Holder { field: r };
    let t: (*const u8,) = (r,);
    let arr: [*const u8; 1] = [r];
    let m: *const u8 = match 0 { _ => r };
    let blk: *const u8 = { r };
    let tl = tail(r);
    let er = early(r);
    println!(
        "{} {} {} {} {} {} {} {} {} {}",
        unsafe { *a }, unsafe { *b }, unsafe { *c }, unsafe { *h.field },
        unsafe { *t.0 }, unsafe { *arr[0] }, unsafe { *m }, unsafe { *blk },
        unsafe { *tl }, unsafe { *er },
    );
}
"#;
    let (_, stdout) = run(source, "every-position");
    assert_eq!(stdout, "3 3 3 3 3 3 3 3 3 3\n");
}

/// The `ptr::` intrinsics check their argument with no declared type at all, so
/// the reference they are written with *is* the pointer rustc infers — this is the
/// exact shape of proc-macro2's `fn read<T>(ptr: *const T) -> T { ptr::read(ptr) }`
/// at the caller, and of `ManuallyDrop`'s field read.
#[test]
fn the_ptr_intrinsics_take_a_reference_where_they_want_a_pointer() {
    let source = r#"
use std::mem::ManuallyDrop;

struct Inner<T> {
    values: Vec<T>,
}

fn main() {
    let m = ManuallyDrop::new(Inner { values: vec![1u8, 2, 3] });
    let values: Vec<u8> = unsafe { std::ptr::read(&m.values) };
    println!("{}", values.len());
    let mut x: i32 = 1;
    unsafe { std::ptr::write(&mut x, 9) };
    println!("{}", x);
    let mut src = [1i32, 2, 3];
    let mut dst = [0i32; 3];
    unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr(), 3) };
    println!("{} {} {}", dst[0], dst[1], dst[2]);
}
"#;
    let (_, stdout) = run(source, "intrinsics");
    assert_eq!(stdout, "3\n9\n1 2 3\n");
}

/// A shared borrow where a `*mut T` is wanted is `E0308`, not a coercion: it would
/// hand the callee write access to a borrow that promised none. The explicit cast
/// is refused by rustc for the same reason, and this build refuses the call.
#[test]
fn a_shared_borrow_never_becomes_a_mutable_pointer() {
    let source = r#"
fn write(p: *mut u8) -> u8 {
    unsafe { *p }
}

fn main() {
    let x: u8 = 7;
    println!("{}", write(&x));
}
"#;
    let stderr = refuse(source, "shared-to-mut");
    assert!(stderr.contains("E0308"), "the refusal does not carry E0308:\n{stderr}");
    assert!(stderr.contains("`*mut u8`"), "the refusal does not name the target:\n{stderr}");
}

/// The coercion looks at the reference, never through it: a borrow of a `String`
/// field is one ordinary reference whose pointee is not the element, and rustc
/// answers `E0308` rather than handing over the header's address.
#[test]
fn a_borrow_is_never_coerced_through_a_second_layer() {
    let source = r#"
fn take(p: *const u8) -> u8 {
    unsafe { *p }
}

struct Named {
    name: String,
}

fn main() {
    let s = Named { name: String::from("hi") };
    println!("{}", take(&s.name));
}
"#;
    let stderr = refuse(source, "through-a-layer");
    assert!(stderr.contains("E0308"), "the refusal does not carry E0308:\n{stderr}");
}

/// A body answering `*const T` from a `&T` hands back the address its signature
/// promises, and one that answered the reference instead would still print the
/// same number — so the read is through a second pointer taken from the first.
#[test]
fn a_body_tail_answers_the_pointer_its_signature_promises() {
    let source = r#"
struct Words {
    first: u8,
}

impl Words {
    fn as_ptr(&self) -> *const u8 {
        &self.first
    }
}

fn main() {
    let w = Words { first: 7 };
    let p: *const u8 = w.as_ptr();
    let q: *const *const u8 = &p;
    println!("{} {}", unsafe { *p }, unsafe { **q });
}
"#;
    let (_, stdout) = run(source, "body-tail");
    assert_eq!(stdout, "7 7\n");
}
