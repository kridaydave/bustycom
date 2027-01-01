//! An unannotated closure parameter is settled by a later call of the closure
//! rather than refused at the closure expression.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_closure_parameter_takes_its_type_from_a_call_site() {
    let dir = std::env::temp_dir().join(format!("bustc-closure-param-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
struct Sp<T> {
    val: T,
}

impl<T> Sp<T> {
    fn new(val: T) -> Self {
        Sp { val }
    }
}

enum C {
    A,
}

fn main() {
    let cs = |kind| Sp::new(kind);
    let x = cs(C::A);
    let y = x.val;
    let _ = y;
    println!("ok");
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "the closure parameter is inferred from the call; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
