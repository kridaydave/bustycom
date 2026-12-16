//! The conversion a call selects is a pair — self type *and* the trait's argument.
//!
//! An enum may implement one trait at two argument lists, and both impls write
//! their method on the same self type, so a lookup that keys on the self type
//! alone answers both `?` in one body with the first impl's method: the second
//! refuses `expected A, found B` on a program rustc compiles.
//!
//! The second half is the generic impl. A header argument written as a parameter
//! (`impl<T: Into<String>> From<T> for E`) matches every type, so reading the
//! headers in declaration order hands it the conversion an impl that *names* the
//! argument should answer, and its own bound then refuses the program. What these
//! tests pin is that the named argument wins, the generic one still answers where
//! nothing names the type, and a pair no impl covers stays refused.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-from-selection-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// Whether `compiler` refuses `source`, and the diagnostics it wrote.
fn refusal(compiler: &Path, source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "`{name}` was accepted");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

const TWO_IMPLS: &str = r#"
struct Int;
struct Float;

enum E {
    A(Int),
    B(Float),
}

impl From<Int> for E {
    fn from(_e: Int) -> E {
        E::A(Int)
    }
}

impl From<Float> for E {
    fn from(_e: Float) -> E {
        E::B(Float)
    }
}
"#;

/// Two `?` in one body whose errors are two different types the same enum
/// converts: each `?` takes its own impl, so the body runs.
#[test]
fn two_conversions_in_one_body_pick_their_own_impl() {
    let source = format!(
        "{TWO_IMPLS}
fn int() -> Result<i32, Int> {{
    Ok(1)
}}

fn float() -> Result<i32, Float> {{
    Ok(2)
}}

fn total() -> Result<(), E> {{
    let a = int()?;
    let b = float()?;
    println!(\"{{}}\", a + b);
    Ok(())
}}

fn main() {{
    let _ = total();
}}
"
    );
    assert_eq!(same_as_rustc(&source, "qmark"), "3\n");
}

/// The associated-function spelling of the same two impls selects the same way.
#[test]
fn the_path_call_selects_the_same_pair() {
    let source = format!(
        "{TWO_IMPLS}
fn main() {{
    let a = E::from(Int);
    let b = E::from(Float);
    match a {{
        E::A(_) => print!(\"A\"),
        E::B(_) => print!(\"B\"),
    }}
    match b {{
        E::A(_) => print!(\" A\\n\"),
        E::B(_) => print!(\" B\\n\"),
    }}
}}
"
    );
    assert_eq!(same_as_rustc(&source, "path"), "A B\n");
}

/// An impl that names its argument outranks one generic over it, even written
/// second: the generic header matches every type, so declaration order would give
/// `Marker` the `Into<String>` impl and refuse it.
#[test]
fn a_named_argument_outranks_a_generic_one() {
    let out = same_as_rustc(
        r#"
struct Marker;

enum E {
    S(String),
    M(Marker),
}

impl<T: Into<String>> From<T> for E {
    fn from(t: T) -> E {
        E::S(t.into())
    }
}

impl From<Marker> for E {
    fn from(m: Marker) -> E {
        E::M(m)
    }
}

fn marked() -> Result<i32, Marker> {
    Ok(4)
}

fn text() -> Result<i32, String> {
    Ok(5)
}

fn total() -> Result<(), E> {
    let a = marked()?;
    let b = text()?;
    println!("{}", a + b);
    Ok(())
}

fn main() {
    let _ = total();
}
"#,
        "generic",
    );
    assert_eq!(out, "9\n");
}

/// A conversion no impl covers is still rustc's `E0277`: the selection is a pair,
/// not "the enum has a `From`".
#[test]
fn an_error_no_impl_covers_stays_refused() {
    let source = format!(
        "{TWO_IMPLS}
struct Other;

fn other() -> Result<(), Other> {{
    Err(Other)
}}

fn f() -> Result<(), E> {{
    other()?;
    Ok(())
}}

fn main() {{
    let _ = f();
}}
"
    );
    let ours = refusal(&bustc(), &source, "uncovered");
    let theirs = refusal(Path::new("rustc"), &source, "uncovered-rustc");
    assert!(theirs.contains("E0277"), "rustc refused with something else:\n{theirs}");
    assert!(ours.contains("E0277"), "bustc refused with something else:\n{ours}");
}
