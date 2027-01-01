//! A macro invocation in a block's tail position is the block's value, including
//! when the expansion itself ends in another macro invocation.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_nested_macro_in_tail_position_keeps_its_value() {
    let dir = std::env::temp_dir().join(format!("bustc-macro-tail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
macro_rules! inner {
    () => {
        let mut x = 5u32;
        x
    };
}

macro_rules! outer {
    () => {{
        let y = 3u32;
        inner!()
    }};
}

fn value() -> u32 {
    outer!() + 1
}

fn main() {
    println!("{}", value());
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
        "the nested macro tail compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "6\n");
}
