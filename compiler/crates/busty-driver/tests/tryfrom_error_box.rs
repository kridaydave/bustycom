//! Integer conversion errors and `Infallible` convert into boxed error types.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn try_from_int_error_and_infallible_convert_to_boxed_error() {
    let dir = std::env::temp_dir().join(format!("bustc-tryfrom-box-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::convert::Infallible;
use std::num::TryFromIntError;
fn conv_infallible(e: Infallible) -> Box<dyn std::error::Error + Send + Sync> {
    e.into()
}
fn q() {
    let x: Result<u8, TryFromIntError> = 300i32.try_into();
    let _b: Box<dyn std::error::Error + Send + Sync> = x.unwrap_err().into();
    let _ = conv_infallible;
}
fn main() { q(); println!("ok"); }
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
        "error conversions compile; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
