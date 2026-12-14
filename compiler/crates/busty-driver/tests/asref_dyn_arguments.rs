//! Two `impl AsRef<…>` blocks for one type whose arguments are trait objects.
//!
//! rustc accepts `impl AsRef<dyn Error>` beside `impl AsRef<dyn Error + Send +
//! Sync>`: two trait arguments are two impls, and `anyhow`'s `Error` is written
//! that way (`src/error.rs:1055` and `:1062` of 1.0.105). An argument written in
//! an `impl` header that this build cannot spell used to leave the header
//! argument-less, so the two impls described one type and coherence reported
//! `E0119` — a program rustc accepts refused under a code that says the program
//! is invalid.
//!
//! The corpus cannot hold the acceptance, because the method each impl owes
//! returns `&dyn`, which is a surface this build refuses: the pair is `BUSTY002`
//! whatever coherence says, and the harness's `refuse` verdict reads the first
//! diagnostic. So the two directions are pinned here, on the whole stderr:
//!
//!   * different arguments are not a conflict — no `E0119` anywhere in it;
//!   * the same argument twice is still one impl of one type — `E0119` present.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The whole stderr for one crate compiled as a binary, checkout-free.
fn compile(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-asref-dyn-{}-{name}", std::process::id()));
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

/// `anyhow`'s pair: the two arguments are different types, so there is no impl to
/// conflict with, and the only thing this build has to say about the crate is
/// that it cannot name `&dyn`.
#[test]
fn different_trait_object_arguments_are_not_a_conflict() {
    let stderr = compile(
        "distinct",
        r#"
trait A {}
trait B {}

struct Mark;

impl AsRef<dyn A> for Mark {}
impl AsRef<dyn B> for Mark {}

fn main() {}
"#,
    );
    assert!(
        !stderr.contains("E0119"),
        "two different `dyn` arguments were reported as one impl of one type:\n{stderr}"
    );
}

/// The same argument written twice is one argument, and rustc's `E0119` stands:
/// without this direction the rule above would accept a crate rustc rejects.
#[test]
fn the_same_trait_object_argument_twice_is_still_a_conflict() {
    let stderr = compile(
        "same",
        r#"
trait A {}

struct Mark;

impl AsRef<dyn A> for Mark {}
impl AsRef<dyn A> for Mark {}

fn main() {}
"#,
    );
    assert!(
        stderr.contains("E0119"),
        "one type implemented the same `dyn` argument twice and coherence said nothing:\n{stderr}"
    );
}
