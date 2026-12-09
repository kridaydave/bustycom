//! Lifetimes, accepted and erased.
//!
//! A lifetime constrains how long a borrow lives, and this build has no borrow
//! checker to consult, so it accepts every place the language writes one and erases
//! it before anything is lowered: `&'a T` and `&T` are one type here, and
//! `struct Borrowed<'a>` is a type with no parameters at all once the parameter list
//! is read. That is a divergence from rustc — a program rustc's borrow checker
//! rejects compiles and runs here — and these tests pin both halves of it: what
//! erasure accepts, and the shapes it is not allowed to erase.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-lifetimes-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile one program and run it: `(exit code of the run, stdout, stderr)`.
fn run(source: &str, name: &str) -> (Option<i32>, String, String) {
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
    if !built.status.success() {
        return (built.status.code(), String::new(), stderr);
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        stderr,
    )
}

/// `(exit code, stderr)` for a program expected to be refused before it runs.
fn refuse(source: &str, name: &str) -> (Option<i32>, String) {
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
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// A lifetime parameter, an `impl<'a>` block, a `'b: 'a` bound, a `where 'a: 'b`
/// predicate and a `for<'a>` binder are all erased, and a derive on the type expands
/// with the parameter list erasure left behind — an empty one, which is why
/// `#[derive(Clone, PartialEq)]` on a borrowed struct is the impl rustc writes.
#[test]
fn a_lifetime_is_a_parameter_this_build_erases() {
    let (status, stdout, stderr) = run(
        r#"
#[derive(Clone, Debug, PartialEq)]
struct Borrowed<'a> {
    label: &'a str,
    count: i64,
}

impl<'a> Borrowed<'a> {
    fn total(&self) -> i64 {
        self.count + self.label.len() as i64
    }
}

fn longest<'a, 'b>(first: &'a str, second: &'b str) -> usize
where
    'b: 'a,
{
    if first.len() > second.len() { first.len() } else { second.len() }
}

fn apply<F>(f: F) -> usize
where
    F: for<'a> Fn(&'a str) -> usize,
{
    f("abcd")
}

fn main() {
    let one = Borrowed { label: "abc", count: 4 };
    let two = one.clone();
    println!("{} {}", one.total(), one == two);
    println!("{:?}", one);
    println!("{}", longest("ab", "abcde"));
    println!("{}", apply(|s| s.len()));
}
"#,
        "erased",
    );
    assert_eq!(status, Some(0), "the program compiles and runs; stderr: {stderr}");
    assert_eq!(
        stdout, "7 true\nBorrowed { label: \"abc\", count: 4 }\n5\n4\n",
        "the derive and the erased parameters print what rustc prints"
    );
}

/// `struct Holder { node: &N }` writes no lifetime, and rustc refuses it with
/// `E0106`. This build accepts it: the reference is a pointer it stores and reads,
/// and the borrow it would have to check is the divergence the README names.
#[test]
fn a_reference_field_is_accepted_without_its_lifetime() {
    let (status, stdout, stderr) = run(
        r#"
struct N { v: i64 }

struct Holder { node: &N }

fn main() {
    let n = N { v: 7 };
    let h = Holder { node: &n };
    println!("{}", h.node.v);
}
"#,
        "no-lifetime",
    );
    assert_eq!(status, Some(0), "a reference field needs no lifetime written here; stderr: {stderr}");
    assert_eq!(stdout, "7\n", "the field reads the value it borrows");
}

/// Erasure is of lifetimes only. A lifetime written where a type belongs is still
/// refused, and mutability is not a lifetime: `&` and `&mut` stay different types,
/// so writing through a `&` is `E0594` here as it is in rustc.
#[test]
fn erasure_does_not_reach_a_type_position_or_mutability() {
    let (code, stderr) = refuse(
        "struct S<'a> { r: &'a str }\nfn f<'a>() -> 'a { panic!(\"x\") }\nfn main() { println!(\"{}\", 1); }\n",
        "lifetime-as-type",
    );
    assert_eq!(code, Some(1), "a lifetime in a type position is refused:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "and it is coded:\n{stderr}");

    let (code, stderr) = refuse(
        "struct S { n: i64 }\nfn main() { let s = S { n: 1 }; let r = &s; r.n = 2; println!(\"{}\", s.n); }\n",
        "mut-through-shared",
    );
    assert_eq!(code, Some(1), "a write through a `&` is refused:\n{stderr}");
    assert!(stderr.contains("E0594"), "with rustc's code for a write behind a shared reference:\n{stderr}");
}
