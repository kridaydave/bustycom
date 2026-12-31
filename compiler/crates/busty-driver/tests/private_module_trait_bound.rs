//! A dependency files a trait under its public re-export path while a carried
//! method's bound names the private module that declares it. The bound must
//! still resolve, or a non-implementor passes where rustc refuses it.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_method_bound_through_a_private_module_resolves() {
    let dir = std::env::temp_dir().join(format!("bustc-private-module-bound-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"mod lookahead {
    pub trait Peek {
        fn peek() -> bool;
    }
    pub struct Eq;
    impl Peek for Eq {
        fn peek() -> bool {
            true
        }
    }
}
pub mod parse {
    pub use crate::lookahead::Peek;
}
pub use lookahead::Eq;
pub struct Buffer(pub u32);
impl Buffer {
    pub fn peek<T: parse::Peek>(&self, _token: T, yes: bool) -> bool {
        yes
    }
}
"#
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
        r#"struct Nope;
fn main() {
    let b = dep::Buffer(0);
    let _ = b.peek(Nope, true);
}
"#,
    )
    .expect("the app is written out");
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--extern")
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "a non-implementor is refused:\n{stderr}");
    assert!(
        stderr.contains("E0277") && stderr.contains("Peek"),
        "the refusal names the missing trait bound:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
