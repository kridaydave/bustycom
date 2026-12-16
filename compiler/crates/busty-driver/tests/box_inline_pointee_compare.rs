//! A box compares its pointee, whichever spelling of a box it is.
//!
//! `Box<str>` carries its pointee inline — `Ty::BoxStr`, no store row names `str`
//! as a value — and the comparison arm read a pointee from a store row alone. So a
//! pair of boxed texts had no arm: `&a != &b` on two `Box<str>` was `E0277`, on a
//! program rustc runs. `serde_core` reaches it through
//! `#[derive(Clone, PartialEq)] struct Error { err: ErrorImpl }`, where
//! `type ErrorImpl = Box<str>` and the derive compares `&self.err` with
//! `&other.err`.
//!
//! The answer must be the pointee's for every box spelling and not a `Box<str>`
//! special case, so the second test asks the other inline spelling — `Box<[T]>` —
//! and pins that it refuses *by name* rather than answering. A boxed slice's deref
//! names its elements, not the two-word view a slice comparison reads, and the
//! shape answered `true` over two boxes of the same bytes before it was refused: a
//! wrong answer is worse than a refusal, and this test is what keeps the arm from
//! being widened back over it silently.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-box-inline-{}-{name}", std::process::id()));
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

/// A `Box<str>` behind a reference, and a derived `PartialEq` over a field whose
/// written type is a name that stands for one: the answers are rustc's, and the
/// second word of the first line is what tells a pointee comparison from a
/// comparison of the two boxes' addresses.
#[test]
fn a_boxed_text_compares_through_its_pointee_behind_a_reference() {
    let source = r#"
type Impl = Box<str>;

#[derive(PartialEq)]
struct Error {
    err: Impl,
}

fn main() {
    let a: Box<str> = Box::from("alpha");
    let b: Box<str> = Box::from("beta");
    let a2: Box<str> = Box::from("alpha");
    println!("{} {} {}", &a == &a2, &a != &b, a == a2);
    println!("{} {}", a < b, &a < &b);
    let e = Error { err: Box::from("boom") };
    let f = Error { err: Box::from("bang") };
    let g = Error { err: Box::from("boom") };
    println!("{} {} {}", e == f, e == g, e != f);
}
"#;
    let (_, stdout) = run(source, "text");
    assert_eq!(stdout, "true true true\ntrue true\nfalse true true\n");
}

/// The other inline spelling is refused by name rather than answered: a boxed
/// slice has no read here that gives a slice comparison its two words.
#[test]
fn a_boxed_slice_refuses_by_name() {
    let source = r#"
fn main() {
    let v: Vec<u8> = vec![1, 2];
    let w: Vec<u8> = vec![1, 3];
    let s: &[u8] = &v;
    let t: &[u8] = &w;
    let p: Box<[u8]> = Box::from(s);
    let q: Box<[u8]> = Box::from(t);
    println!("{}", &p == &q);
}
"#;
    let stderr = refuse(source, "slice");
    assert!(
        stderr.contains("a comparison of two boxes of a slice"),
        "the refusal does not name the shape:\n{stderr}"
    );
}
