//! A carried generic body that calls an inherent method on a generic dependency
//! type (`Pair<u32, X>::first`) carries the concrete receiver self type, so the
//! dependent can substitute its own type parameters into it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-carried-method-self-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(
        &file,
        r#"
pub struct Pair<A, B> {
    pub a: A,
    pub b: B,
}

impl<A, B> Pair<A, B> {
    pub fn first(&self) -> &A {
        &self.a
    }
}

pub fn head<X>(p: &Pair<u32, X>) -> u32 {
    *p.first()
}
"#,
    )
    .expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_carried_body_carries_the_receiver_self_type_of_a_generic_method() {
    let dir = scratch();
    let (built, stderr) = build_dep(&bustc(), &dir);
    assert!(built, "the dependency did not build:\n{stderr}");
    let file = dir.join("probe.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let p = dep::Pair { a: 7u32, b: 9u8 };
    println!("{}", dep::head(&p));
}
"#,
    )
    .expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(
        out.status.success(),
        "the generic method body instantiates; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
}
