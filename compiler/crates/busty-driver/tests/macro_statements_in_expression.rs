//! A macro expanding to statements is refused in expression position.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_statement_expansion_is_not_an_expression_in_a_source_block_tail() {
    let dir = std::env::temp_dir().join(format!("bustc-stmt-macro-expr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
macro_rules! m {
    () => {
        let mut x = 1u32;
        x = x + 1;
        x
    };
}
fn f() -> u32 { m!() }
fn main() { println!("{}", f()); }
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !compiled.status.success(),
        "a statement-only expansion is not an expression; stderr: {stderr}"
    );
    assert!(stderr.contains("expanded to tokens that are not an expression"), "stderr: {stderr}");
}
