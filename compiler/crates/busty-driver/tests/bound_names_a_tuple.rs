//! A bound failure names the type the program wrote, in rustc's own sentence.
//!
//! `the trait bound `{tuple}: Copy` is not satisfied` is a sentence about nothing: the
//! members are what make `(String, u8)` not `Copy`, and rustc names the one that failed
//! *and* the type holding it — `the trait bound `String: Copy` is not satisfied in
//! `(String, u8)``. So does this now, and the three tests below pin all three shapes of
//! that rule:
//!
//!   * a tuple descends to the leaf member and names the tuple;
//!   * an array of a leaf is named whole (`[String; 2]: Copy`);
//!   * an array of a *tuple* descends into the tuple, as rustc does, rather than naming
//!     the array — `[(u8, String); 2]` used to print `[{tuple}; 2]`.
//!
//! The corpus cannot hold this: an `error` row is compared on rustc's code, and `phrase`
//! pins a `refuse` row's sentence only. So the text is held here, on the whole stderr,
//! the way `asref_dyn_arguments.rs` holds its two directions.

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

/// `fn pair<T: Copy>` given a tuple of a buffer and a scalar: rustc's sentence names
/// `String` and the tuple, not the tuple alone.
#[test]
fn a_tuple_bound_failure_names_the_member_and_the_tuple() {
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
        stderr.contains("the trait bound `String: Copy` is not satisfied in `(String, u8)`"),
        "the sentence should be rustc's, and it reads:\n{stderr}"
    );
    assert!(!stderr.contains("{tuple}"), "a placeholder is not a name for a type the program wrote:\n{stderr}");
    assert!(stderr.contains("E0277"), "and it is still rustc's code:\n{stderr}");
}

/// An array whose element is the buffer itself: rustc names the array whole, with no
/// "in" clause, and so does this.
#[test]
fn an_array_of_a_leaf_is_named_whole() {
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
        "the sentence should name the array, and it reads:\n{stderr}"
    );
    assert!(stderr.contains("E0277"), "and it is still rustc's code:\n{stderr}");
}

/// An array of tuples descends into the tuple, as rustc does: the failing type is a
/// member of the element, not the array — which is where `[{tuple}; 2]` came from.
#[test]
fn an_array_of_tuples_names_the_member_and_the_tuple() {
    let stderr = compile(
        "array-of-tuples",
        r#"
fn pair<T: Copy>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let a = [(1u8, String::from("x")), (2u8, String::from("y"))];
    let p = pair(a);
    let (x, y) = p;
    println!("{}", x[0].1);
}
"#,
    );
    assert!(
        stderr.contains("the trait bound `String: Copy` is not satisfied in `(u8, String)`"),
        "the sentence should descend to the element's member, and it reads:\n{stderr}"
    );
    assert!(!stderr.contains("{tuple}"), "and never a placeholder:\n{stderr}");
    assert!(stderr.contains("E0277"), "and it is still rustc's code:\n{stderr}");
}
