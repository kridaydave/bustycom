//! A closure argument to an `FnOnce` bound whose return type is a `Result`
//! type alias must see the aliased `Result` when it uses `?`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn question_mark_in_a_closure_sees_an_aliased_result_return() {
    let dir = std::env::temp_dir().join(format!("bustc-closure-qmark-alias-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("qmark.rs");
    std::fs::write(
        &source,
        r#"struct E;
type R<T> = Result<T, E>;
fn call<F: FnOnce(u32) -> R<()>>(f: F) { let _ = f; }
fn main() {
    call(|x| {
        let y: u32 = Ok(1)?;
        let _ = x + y;
        Ok(())
    });
    println!("ok");
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("qmark");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build lost the aliased return bound:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
