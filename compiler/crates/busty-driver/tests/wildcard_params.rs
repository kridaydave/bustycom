//! Multiple wildcard parameters are anonymous and do not bind the same name twice.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn two_wildcard_parameters_are_not_a_duplicate_name() {
    let dir = std::env::temp_dir().join(format!("bustc-wildcard-params-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::ffi::OsStr;
fn f<T, I>(_: &str, _: I) -> u32
where
    T: AsRef<str>,
    I: IntoIterator<Item = T>,
{
    3
}
fn main() {
    println!("{}", f::<&str, Vec<&str>>("a", vec!["b"]));
    let _ = OsStr::new("x");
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
        "wildcard parameters compile; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
}
