//! `Clone` for a box of an *unsized* pointee: `Box<[T]>`, and the two spellings
//! beside it.
//!
//! rustc's row is generic — `impl<T: Clone> Clone for Box<T>` — with one written by
//! hand for `Box<str>` because `str` is not `Clone`, and no row at all for
//! `Box<dyn Trait>` because `dyn Trait: Clone` does not hold. This build carries the
//! generic row and the text row (`CORE_BOX_ROWS`) and answered an *owned* pointee at
//! a call site; the boxed slice's lookup found nothing and refused `E0599`, and
//! `memchr`'s `#[derive(Clone)] enum Imp<'a> { Borrowed(&'a [u8]), Owned(Box<[u8]>) }`
//! reaches it at `src/cow.rs:17`.
//!
//! The arm is a *fresh block* read from the pair the box holds — `Box::from(&x[..])`
//! — so the first test writes into the clone's element and pins that the original
//! still reads its own value. A row that copied the pointer would satisfy every
//! `len` and leave two owners of one allocation, and the write is what makes that
//! visible without printing an address, which this build has no surface for.
//!
//! `Box<[T]>` copies its elements' bytes and has nothing to call per element, so an
//! element that owns storage is refused by name rather than copied into two owners:
//! the second test pins that sentence.
//!
//! The same box answers `Debug` one trait over — memchr's enum is
//! `#[derive(Clone, Debug)]`, so a `Clone` that resolves while the debug refuses
//! moves nothing. rustc reaches it through `impl<T: Debug> Debug for Box<T>` and
//! `[T]`'s own impl, and the element list is the pointee's.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-box-clone-unsized-{}-{name}", std::process::id()));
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

/// A boxed slice clones into a block of its own, at two element widths and behind a
/// derived `Clone` — and the write into one clone is what tells a fresh block from a
/// copied pointer.
#[test]
fn a_boxed_slice_clones_into_a_fresh_block() {
    let source = r#"
#[derive(Clone)]
enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

#[derive(Clone)]
struct Holder {
    bytes: Box<[i64]>,
}

fn main() {
    let a = [1u8, 2, 3];
    let numbers = [1i64, 2, 3];
    let b: Box<[u8]> = Box::from(&a[..]);
    let mut c = b.clone();
    c[1] = 9;
    println!("{} {} {} {}", b.len(), c.len(), b[1], c[1]);
    let ints: Box<[i64]> = Box::from(&numbers[..]);
    let ints_copy = ints.clone();
    println!("{} {} {}", ints[0], ints_copy[2], ints_copy.len());
    let h = Holder { bytes: Box::from(&numbers[..]) };
    let g = h.clone();
    println!("{} {}", h.bytes[1], g.bytes[1]);
    let owned: Imp = Imp::Owned(Box::from(&a[..]));
    let copied = owned.clone();
    match copied {
        Imp::Owned(v) => println!("{}", v[2]),
        Imp::Borrowed(_) => println!("borrowed"),
    }
}
"#;
    let (_, stdout) = run(source, "fresh");
    assert_eq!(stdout, "3 3 2 9\n1 3 3\n2 2\n3\n");
}

/// `{:?}` of a boxed slice is the element list of the block it owns — the same
/// `[1, 2, 3]` rustc writes — including the empty box, whose pair is a null data
/// word and a length of zero.
#[test]
fn a_boxed_slice_debugs_as_its_element_list() {
    let source = r#"
fn main() {
    let a = [1u8, 2, 3];
    let b: Box<[u8]> = Box::from(&a[..]);
    println!("{:?}", b);
    let one = [0u8];
    let empty: Box<[u8]> = Box::from(&one[0..0]);
    println!("{:?}", empty);
    println!("{:?} {}", b, b.len());
}
"#;
    let (_, stdout) = run(source, "debug");
    assert_eq!(stdout, "[1, 2, 3]\n[]\n[1, 2, 3] 3\n");
}

/// `{}` of a boxed slice is rustc's E0277: `[u8]` implements `Debug` and not
/// `Display`, and the sentence names the unsized slice rather than the box.
#[test]
fn a_boxed_slice_has_no_display() {
    let source = r#"
fn main() {
    let a = [1u8, 2, 3];
    let b: Box<[u8]> = Box::from(&a[..]);
    println!("{}", b);
}
"#;
    let stderr = refuse(source, "display");
    assert!(
        stderr.contains("`[u8]` doesn't implement `std::fmt::Display`"),
        "the refusal does not name the slice:\n{stderr}"
    );
}

/// A boxed slice whose element owns storage is refused by name: the copy would be
/// the elements' bytes, which is two owners of one buffer.
#[test]
fn a_boxed_slice_of_an_owning_element_refuses_by_name() {
    let source = r#"
fn never(b: Box<[String]>) -> usize {
    let c = b.clone();
    c.len()
}

fn main() {
    println!("unreachable");
}
"#;
    let stderr = refuse(source, "owning");
    assert!(
        stderr.contains("a `clone` of a box of a slice of `String`"),
        "the refusal does not name the shape:\n{stderr}"
    );
}

/// A boxed slice that is not a place has nowhere to read its elements from, so the
/// clone is refused by name rather than read out of a temporary.
#[test]
fn a_boxed_slice_that_is_not_a_place_refuses_by_name() {
    let source = r#"
fn main() {
    let a = [1u8, 2];
    let c = Box::from(&a[..]).clone();
    println!("{}", c.len());
}
"#;
    let stderr = refuse(source, "temporary");
    assert!(
        stderr.contains("is not a place"),
        "the refusal does not name the shape:\n{stderr}"
    );
}
