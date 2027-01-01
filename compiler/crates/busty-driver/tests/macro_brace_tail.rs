//! A brace-delimited macro in a block tail may expand to items and statements
//! ending in an expression, as serde_core's `deserialize_enum!` does.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_brace_macro_in_tail_position_keeps_its_expansion_value() {
    let dir = std::env::temp_dir().join(format!("bustc-brace-tail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
macro_rules! m {
    () => {
        struct S;
        fn q() -> u32 { 1 }
        q()
    };
}
fn f() -> u32 { m!{} }
fn main() { println!("{}", f()); }
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    let ran = compiled.status.success().then(|| Command::new(out.join("probe")).output().expect("the program runs"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compiled.status.success(), "the program compiles; stderr: {stderr}");
    let ran = ran.expect("the program was built");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");
}
