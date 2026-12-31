//! A `PartialEq<Rhs>` impl whose self type is `&Foreign`: the operator must pick
//! the reference impl, not the pointee's impl or the text fallback.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_reference_impl_answers_the_comparison() {
    let dir = std::env::temp_dir().join(format!("bustc-ref-partial-eq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("cmp.rs");
    std::fs::write(
        &source,
        r#"use std::path::Path;
struct Symbol(&'static str);
impl PartialEq<Symbol> for &Path {
    fn eq(&self, other: &Symbol) -> bool {
        let _ = other;
        true
    }
}
fn main() {
    let p = Path::new("x");
    let s = Symbol("x");
    println!("{} {}", p == s, p != s);
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("cmp");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused the reference impl:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true false\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
