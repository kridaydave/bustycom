//! A dependency method bounded on a trait whose blanket impl makes a closure
//! callable: the method metadata's trait bound must reach the closure hint so
//! `?` inside the closure sees the `Result` return.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_dependency_trait_bound_types_a_closure_argument() {
    let dir = std::env::temp_dir().join(format!("bustc-method-bound-qmark-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"pub struct E;
pub trait Parser {
    type Output;
}
impl<F, T> Parser for F
where
    F: FnOnce(u32) -> Result<T, E>,
{
    type Output = T;
}
pub struct MetaList(pub u32);
impl MetaList {
    pub fn parse_args_with<F: Parser>(&self, _f: F) -> u32 { 1 }
}
"#,
    )
    .expect("the dependency is written out");
    let dep = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2024", "--crate-type", "lib", "--emit=metadata,link", "--out-dir"])
        .arg(&dir)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&dep.stderr);
    assert!(dep.status.success(), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        r#"fn main() {
    let m = dep::MetaList(0);
    let _: u32 = m.parse_args_with(|input| {
        let _: u32 = Ok(1)?;
        let _ = input;
        Ok(())
    });
    println!("ok");
}
"#,
    )
    .expect("the app is written out");
    let binary = dir.join("app");
    let dep_extern = format!("dep={}", dir.join("libdep.rlib").display());
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(format!("--extern"))
        .arg(&dep_extern)
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the app compiles:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
