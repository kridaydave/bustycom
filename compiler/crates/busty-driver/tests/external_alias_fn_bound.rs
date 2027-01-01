use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn an_external_result_alias_settles_a_fn_bound_generic() {
    let dir = std::env::temp_dir().join(format!("bustc-external-alias-fn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"pub type Result<T> = core::result::Result<T, ()>;
pub fn helper() -> Result<Option<u32>> {
    Ok(None)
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
        r#"fn get<T, F, R>(_f: F) -> dep::Result<()>
where
    T: Clone,
    F: Fn() -> dep::Result<R>,
    R: Into<Option<T>>,
{
    Ok(())
}
fn main() {
    get(dep::helper).unwrap();
    println!("ok");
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
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
