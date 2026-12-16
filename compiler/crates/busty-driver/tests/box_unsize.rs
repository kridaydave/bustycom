//! `Box<[T; N]>` where a `Box<[T]>` is wanted: rustc's unsizing of an owning
//! pointer.
//!
//! `&[T; N]` already coerced into a `&[T]` here — the arm builds the slice out of
//! the array's place — and every boxed spelling of the same array refused at the
//! annotation instead: `E0308 expected `Box<[u8]>`, found `Box<[u8; 3]>`` for both
//! `Box::from([1u8, 2, 3])` and `Box::new([7u8, 8])`. The gap was the box, not the
//! array, so the answer is one arm in `coerce` beside the reference's: the address
//! the box holds becomes the pair's data word, the array's own length its second.
//!
//! Nothing is allocated, copied or freed, so the tests that matter are the ones
//! about ownership: a write into the coerced box has to be the block's, a binding
//! that gives its box up has to be moved out of, and the pair's length has to be
//! the array's rather than whatever word followed the address.
//!
//! The two refusals beside it are the directions the arm must not widen into: an
//! array of another length into a fixed-size target, and a `Box<dyn Trait>` whose
//! source implements nothing.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-box-unsize-{}-{name}", std::process::id()));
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

/// An array's box becomes a boxed slice at every position a coercion reaches: the
/// annotation, a moved binding, a struct field, a call argument — and the values
/// it answers are the array's own.
#[test]
fn an_array_box_unsizes_into_a_boxed_slice() {
    let source = r#"
struct Holder {
    bytes: Box<[u8]>,
}

fn takes(bytes: Box<[u8]>) -> usize {
    bytes.len()
}

fn main() {
    let mut a: Box<[u8]> = Box::from([1u8, 2, 3]);
    a[1] = 9;
    println!("{} {} {}", a.len(), a[0], a[1]);
    let b: Box<[u8]> = Box::new([7u8, 8]);
    println!("{} {}", b.len(), b[1]);
    let src = [4u8, 5, 6, 7];
    let c: Box<[u8]> = Box::new(src);
    println!("{} {}", c.len(), c[3]);
    let d = Box::new([8u8, 9]);
    let e: Box<[u8]> = d;
    println!("{} {}", e.len(), e[1]);
    let h = Holder { bytes: Box::new([1u8, 2, 3, 4]) };
    println!("{} {}", h.bytes.len(), h.bytes[2]);
    println!("{}", takes(Box::new([5u8; 6])));
    let wide: Box<[u16]> = Box::new([9u16, 8, 7]);
    println!("{} {}", wide.len(), wide[0]);
    let pair: (Box<[u8]>, u8) = (Box::new([2u8, 4, 6]), 7);
    println!("{} {} {}", pair.0.len(), pair.0[2], pair.1);
    a = Box::new([9u8, 8]);
    println!("{} {}", a.len(), a[0]);
}
"#;
    let (_, stdout) = run(source, "every-position");
    assert_eq!(stdout, "3 1 9\n2 8\n4 7\n2 9\n4 3\n6\n3 9\n3 6 7\n2 9\n");
}

/// An assignment is a coercion site too. Without the coercion the one-word box is
/// stored where the two-word pair is expected and the length read back afterwards
/// is whatever word followed the address — so this test reads the length after the
/// write rather than before it, at both a plain binding and a tuple element.
#[test]
fn an_assignment_writes_the_pair_not_the_box() {
    let source = r#"
fn main() {
    let mut a: Box<[u8]> = Box::from([1u8, 2, 3]);
    a = Box::new([9u8, 8]);
    println!("{} {} {}", a.len(), a[0], a[1]);
    let mut t: (Box<[u8]>, u8) = (Box::new([1u8]), 0);
    t.0 = Box::new([4u8, 5, 6]);
    println!("{} {} {}", t.0.len(), t.0[2], t.1);
}
"#;
    let (_, stdout) = run(source, "assignment-pair");
    assert_eq!(stdout, "2 9 8\n3 6 0\n");
}

/// The pair the coercion builds is over the block the box already owned, so a
/// write through it is the original's — and a second box written after it is its
/// own. A conversion that copied the elements would print the copy's value here.
#[test]
fn the_unsized_box_is_the_block_the_box_owned() {
    let source = r#"
fn main() {
    let mut a: Box<[u8]> = Box::from([1u8, 2, 3]);
    let mut b: Box<[u8]> = Box::new([4u8, 5]);
    a[2] = 30;
    b[0] = 40;
    println!("{} {} {} {}", a[0], a[2], b[0], b[1]);
    let moved = Box::new([6u8, 7]);
    let mut pair: Box<[u8]> = moved;
    pair[1] = 70;
    println!("{} {}", pair.len(), pair[1]);
}
"#;
    let (_, stdout) = run(source, "one-owner");
    assert_eq!(stdout, "1 30 40 5\n2 70\n");
}

/// The coercion moves the block: the binding it came from is out of reach
/// afterwards, exactly as rustc says (`E0382`). Two owners of one block would let
/// this print.
#[test]
fn a_box_given_to_a_boxed_slice_is_moved_out_of() {
    let source = r#"
fn main() {
    let c = Box::new([1u8, 2]);
    let d: Box<[u8]> = c;
    println!("{}", d.len());
    println!("{}", c.len());
}
"#;
    let stderr = refuse(source, "moved-out-of");
    assert!(stderr.contains("E0382"), "the refusal does not carry E0382:\n{stderr}");
    assert!(stderr.contains("`c`"), "the refusal does not name the binding:\n{stderr}");
}

/// An array of another length into a fixed-size target is `E0308`, not an
/// unsizing: the length the pair would carry is the one the target wrote.
#[test]
fn an_array_of_the_wrong_length_still_refuses() {
    let source = r#"
fn main() {
    let x: Box<[u8; 4]> = Box::new([1u8, 2, 3]);
    println!("{}", x.len());
}
"#;
    let stderr = refuse(source, "wrong-length");
    assert!(stderr.contains("E0308"), "the refusal does not carry E0308:\n{stderr}");
}

/// A source that does not implement an element type is not unsized into one: the
/// elements must be the target's own, so `Box<[u16]>` from a `[u8; 2]` is `E0308`.
#[test]
fn an_array_of_another_element_type_still_refuses() {
    let source = r#"
fn main() {
    let x: Box<[u16]> = Box::new([1u8, 2]);
    println!("{}", x.len());
}
"#;
    let stderr = refuse(source, "wrong-element");
    assert!(stderr.contains("E0308"), "the refusal does not carry E0308:\n{stderr}");
}

/// A `Box<dyn Trait>` from a type that implements nothing is `E0277`: the object's
/// table is the trait's own question, and the array's arm is not a door around it.
#[test]
fn an_object_whose_source_implements_nothing_still_refuses() {
    let source = r#"
trait Show {
    fn show(&self) -> u8;
}

struct Loud {
    level: u8,
}

fn main() {
    let d: Box<dyn Show> = Box::new(Loud { level: 1 });
    println!("{}", d.show());
}
"#;
    let stderr = refuse(source, "object-bound");
    assert!(stderr.contains("E0277"), "the refusal does not carry E0277:\n{stderr}");
    assert!(stderr.contains("Show"), "the refusal does not name the trait:\n{stderr}");
}
