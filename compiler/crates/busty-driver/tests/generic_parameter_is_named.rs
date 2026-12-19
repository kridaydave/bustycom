//! A refusal names the declaration's **parameter**, never the placeholder this
//! compiler renders a `Ty::Param`/`Ty::ParamRef` with when nothing tells it a name.
//!
//! `fn first<T>(v: &Vec<T>) -> &T` is refused here — a returned borrow with no `&`
//! receiver or `&` parameter to take its lifetime from — and the sentence read
//! `a function that returns a reference (`&{type parameter}`) with no `&` parameter
//! or receiver to borrow from`. `{type parameter}` is this compiler's internal token
//! for "a parameter whose name I was not given", and a user reading it is looking at
//! a word no program contains and no manual documents. rustc spells that type `&T`.
//!
//! `scripts/check_diagnostics.py` cannot catch this one: the placeholder arrives as
//! the *value* of a `format!` slot, so the source holds `` `&{}` `` and looks clean.
//! The check there refuses a message that *hard-codes* one; this test refuses the
//! value, by reading the sentence off the compiler.
//!
//! Its neighbour test holds the same rule from the other side: a call into a
//! dependency's generic function used to answer `E0308 expected {type parameter},
//! found u32`, and `function_parameter_arity.rs` asserts that placeholder absent.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-param-name-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The compiler's stderr for one program, refused.
fn refused(src: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--crate-type", "lib", "--emit=metadata"])
        .arg("-o")
        .arg(dir.join("probe.rmeta"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{name}: a shape with no borrow source compiled:\n{stderr}");
    stderr
}

/// The returned type is quoted with the parameter's own name.
#[test]
fn a_returned_parameter_names_the_parameter() {
    let stderr = refused(
        r#"
pub fn first<T>(v: &Vec<T>) -> &T {
    &v[0]
}
"#,
        "named",
    );
    assert!(
        stderr.contains("`&T`"),
        "the refusal does not name the parameter it is about:\n{stderr}"
    );
    assert!(
        !stderr.contains("{type parameter}"),
        "the internal placeholder reached a user's diagnostic:\n{stderr}"
    );
}

/// Under a parameter that is not the first: the name is read from the declaration,
/// not assumed to be the position's.
#[test]
fn a_parameter_that_is_not_the_first_is_named_too() {
    let stderr = refused(
        r#"
pub fn pick<E, T>(v: &Vec<T>, _e: E) -> &T {
    &v[0]
}
"#,
        "not-first",
    );
    assert!(stderr.contains("`&T`"), "the refusal names the wrong parameter:\n{stderr}");
    assert!(!stderr.contains("{type parameter}"), "the internal placeholder reached a diagnostic:\n{stderr}");
}
