//! A generic function that calls a `FnMut` parameter whose call-bound return is
//! an alias (`Result<T>`) must carry its body across a crate boundary.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_generic_fnmut_call_body_is_carried() {
    let dir = std::env::temp_dir().join(format!("bustc-generic-fnmut-call-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"pub struct Error;
pub type Result<T> = core::result::Result<T, Error>;
pub struct Meta {
    pub x: u32,
}
pub fn parse_nested_meta(mut logic: impl FnMut(Meta) -> Result<()>) -> Result<()> {
    logic(Meta { x: 1 })?;
    Ok(())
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
    let r = dep::parse_nested_meta(|m: dep::Meta| -> dep::Result<()> {
        print!("{}", m.x);
        Ok(())
    });
    println!(" {:?}", r.is_ok());
}
"#,
    )
    .expect("the app is written out");
    let binary = dir.join("app");
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg("--extern")
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the app compiles:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 true\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
