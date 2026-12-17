//! A `for` over a `Vec` reads an element at exactly the element's width.
//!
//! The loop's own lowering is right about the address: the element of a
//! `Vec<One>` (a one-byte struct) is `getelementptr %adt, ptr %data, i64 %i`, a
//! stride of one. The read the native encoder emitted for it was eight bytes
//! wide, because every type that is not one of its four integer scalars was
//! loaded as a word — so the second turn of the loop took seven bytes of the
//! elements after it. The answers were correct, which is why no corpus row and no
//! gate can see it: an out-of-bounds read that lands in readable memory answers
//! correctly until an allocator puts the block against a page edge (BUST-687).
//!
//! So the first instrument here is valgrind's, on programs whose elements are on
//! the heap, and the second is the answer itself, against the values rustc prints
//! for the same source — a narrowing that lost the value would pass the first and
//! fail the second.
//!
//! It needs valgrind, which the shipped build requires: a check that cannot be
//! required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-for-width-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Elements narrower than a word, walked every way a `for` walks a vector: by
/// value (the owned walk), through `&v`, through `v.iter()`, and an array by
/// reference, with the indexed contrast the brief named as already clean.
const NARROW: &str = r#"
struct One { v: u8 }
struct Two { a: u8, b: u8 }
struct Three { a: u8, b: u8, c: u8 }
struct Padded { a: u16, b: u8 }

fn main() {
    let ones: Vec<One> = vec![One { v: 1 }, One { v: 2 }, One { v: 3 }];
    for x in ones { println!("{}", x.v); }
    let twos: Vec<Two> = vec![Two { a: 4, b: 5 }, Two { a: 6, b: 7 }];
    for x in twos { println!("{} {}", x.a, x.b); }
    let threes: Vec<Three> = vec![Three { a: 8, b: 9, c: 10 }, Three { a: 11, b: 12, c: 13 }];
    for x in threes { println!("{} {} {}", x.a, x.b, x.c); }
    let padded: Vec<Padded> = vec![Padded { a: 1000, b: 14 }, Padded { a: 2000, b: 15 }];
    for x in padded { println!("{} {}", x.a, x.b); }
    let borrowed: Vec<One> = vec![One { v: 21 }, One { v: 22 }];
    for x in &borrowed { println!("{}", x.v); }
    for x in borrowed.iter() { println!("{}", x.v); }
    let values: [One; 3] = [One { v: 31 }, One { v: 32 }, One { v: 33 }];
    for x in &values { println!("{}", x.v); }
    for x in values.iter() { println!("{}", x.v); }
    println!("{}", borrowed[1].v);
}
"#;

/// The answer rustc prints for [`NARROW`].
const NARROW_ANSWER: &str = "1
2
3
4 5
6 7
8 9 10
11 12 13
1000 14
2000 15
21
22
21
22
31
32
33
31
32
33
22
";

/// A word-wide element and a sixteen-byte struct beside it: the read a narrow
/// load must not reach, and the one it must not narrow.
const WIDE: &str = r#"
struct Wide { v: u64 }
struct Mixed { tag: u8, value: u64 }

fn main() {
    let wides: Vec<Wide> = vec![Wide { v: 1234567890123 }, Wide { v: 9876543210 }];
    for x in wides { println!("{}", x.v); }
    let mixed: Vec<Mixed> = vec![Mixed { tag: 7, value: 9000000000 }, Mixed { tag: 8, value: 18446744073709551615 }];
    for x in mixed { println!("{} {}", x.tag, x.value); }
    let borrowed: Vec<Wide> = vec![Wide { v: 42 }];
    for x in &borrowed { println!("{}", x.v); }
}
"#;

/// Elements wider than a byte and narrower than a word, and not a power of two:
/// the widths the load composes from a word read and a narrower one behind it.
const ODD: &str = r#"
struct Five { a: u8, b: u8, c: u8, d: u8, e: u8 }
struct Six { a: u16, b: u16, c: u16 }
struct Seven { a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8 }

fn main() {
    let fives: Vec<Five> = vec![
        Five { a: 1, b: 2, c: 3, d: 4, e: 5 },
        Five { a: 6, b: 7, c: 8, d: 9, e: 10 },
    ];
    for x in fives { println!("{} {} {} {} {}", x.a, x.b, x.c, x.d, x.e); }
    let sixes: Vec<Six> = vec![Six { a: 1, b: 2, c: 3 }, Six { a: 4000, b: 5000, c: 6000 }];
    for x in sixes { println!("{} {} {}", x.a, x.b, x.c); }
    let sevens: Vec<Seven> = vec![
        Seven { a: 1, b: 2, c: 3, d: 4, e: 5, f: 6, g: 7 },
        Seven { a: 8, b: 9, c: 10, d: 11, e: 12, f: 13, g: 14 },
    ];
    for x in sevens { println!("{} {} {} {} {} {} {}", x.a, x.b, x.c, x.d, x.e, x.f, x.g); }
}
"#;

/// The answer rustc prints for [`ODD`].
const ODD_ANSWER: &str = "1 2 3 4 5
6 7 8 9 10
1 2 3
4000 5000 6000
1 2 3 4 5 6 7
8 9 10 11 12 13 14
";

/// The answer rustc prints for [`WIDE`].
const WIDE_ANSWER: &str = "1234567890123
9876543210
7 9000000000
8 18446744073709551615
42
";

fn compile(dir: &Path, source: &str) -> PathBuf {
    let path = dir.join("main.rs");
    std::fs::write(&path, source).expect("the program is written out");
    let binary = dir.join("main");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("this compiler runs");
    assert!(
        built.status.success(),
        "the compiler refused the program: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    binary
}

/// The program's stdout, and valgrind's verdict on it: every invalid access is a
/// failure, named with its report so a red test says which read it saw.
fn run_clean(binary: &Path) -> String {
    let ran = Command::new("valgrind")
        .arg("--error-exitcode=99")
        .arg(binary)
        .output()
        .expect("valgrind runs: this test reads the allocator's own accounting, and stdout cannot see a read past a block");
    let report = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!(
        ran.status.code(),
        Some(0),
        "valgrind reported an invalid access:\n{report}"
    );
    assert!(
        report.contains("ERROR SUMMARY: 0 errors from 0 contexts"),
        "valgrind's summary is not a clean one:\n{report}"
    );
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_for_over_narrow_elements_reads_each_at_its_own_width() {
    let dir = scratch("narrow");
    let binary = compile(&dir, NARROW);
    let printed = run_clean(&binary);
    assert_eq!(printed, NARROW_ANSWER, "the answer, which rustc prints for the same source");
}

#[test]
fn a_for_over_a_word_element_keeps_the_whole_value() {
    let dir = scratch("wide");
    let binary = compile(&dir, WIDE);
    let printed = run_clean(&binary);
    assert_eq!(printed, WIDE_ANSWER, "the answer, which rustc prints for the same source");
}

#[test]
fn a_for_over_an_odd_width_element_reads_its_last_bytes() {
    let dir = scratch("odd");
    let binary = compile(&dir, ODD);
    let printed = run_clean(&binary);
    assert_eq!(printed, ODD_ANSWER, "the answer, which rustc prints for the same source");
}
