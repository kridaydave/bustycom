//! A bound failure names the type the program wrote.
//!
//! `the trait bound `{tuple}: Copy` is not satisfied` is a sentence about nothing: the
//! members are what make `(String, u8)` not `Copy`, rustc names them, and a reader of
//! the diagnostic has no way to tell which of the tuple's types the bound failed on.
//! The corpus cannot hold this — an `error` row is compared on rustc's *code*, and
//! `phrase` pins a `refuse` row's sentence only — so the text is held here, on the whole
//! stderr, the way `asref_dyn_arguments.rs` holds its two directions.
//!
//! Both shapes `#804` found double-freeing on a second read are asked at a `Copy` bound
//! instead: a tuple whose second member is a scalar and an array of buffers. An array
//! named its element before this; a tuple did not, which is why one half of the pair was
//! already right and the other was not.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The whole stderr for one crate compiled as a binary, checkout-free.
fn compile(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-bound-name-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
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
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// `fn pair<T: Copy>` given a tuple of a buffer and a scalar: the bound fails on the
/// tuple, and the sentence has to name the tuple's members rather than `{tuple}`.
#[test]
fn a_tuple_bound_failure_names_its_members() {
    let stderr = compile(
        "tuple",
        r#"
fn pair<T: Copy>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let t = (String::from("x"), 1u8);
    let p = pair(t);
    let (a, b) = p;
    println!("{} {}", a.0, b.1);
}
"#,
    );
    assert!(
        stderr.contains("the trait bound `(String, u8): Copy` is not satisfied"),
        "the sentence should name the tuple's members, and it reads:\n{stderr}"
    );
    assert!(!stderr.contains("{tuple}"), "a placeholder is not a name for a type the program wrote:\n{stderr}");
    assert!(stderr.contains("E0277"), "and it is still rustc's code:\n{stderr}");
}

/// The same question at an array of buffers, which named its element already: the pair
/// is one sentence, so a regression in either half is visible here.
#[test]
fn an_array_bound_failure_names_its_element() {
    let stderr = compile(
        "array",
        r#"
fn pair<T: Copy>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let a = [String::from("a"), String::from("b")];
    let p = pair(a);
    let (x, y) = p;
    println!("{} {}", x[0], y[1]);
}
"#,
    );
    assert!(
        stderr.contains("the trait bound `[String; 2]: Copy` is not satisfied"),
        "the sentence should name the array's element, and it reads:\n{stderr}"
    );
    assert!(stderr.contains("E0277"), "and it is still rustc's code:\n{stderr}");
}
