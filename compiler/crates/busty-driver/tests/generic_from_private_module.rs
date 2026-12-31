//! A generic `From` impl declared in a private module has its body filed under
//! the module's path while the image publishes the trait impl under the public
//! re-export. The method record must carry the body, or a dependent's `.into()`
//! loses a conversion that exists.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_generic_from_impl_in_a_private_module_carries_its_method() {
    let dir = std::env::temp_dir().join(format!("bustc-generic-from-private-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"mod hidden {
    pub struct Wrapper<T>(pub T);
    impl<T> From<T> for Wrapper<T> {
        fn from(value: T) -> Self {
            Wrapper(value)
        }
    }
}
pub use hidden::Wrapper;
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
    let w: dep::Wrapper<u32> = 5u32.into();
    println!("{}", w.0);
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
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "5\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
