//! `str::trim_start_matches`: repeatedly strip a leading text pattern.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn trim_start_matches_strips_every_leading_pattern() {
    let dir = std::env::temp_dir().join(format!("bustc-str-trim-start-matches-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("trim.rs");
    std::fs::write(
        &source,
        r#"fn main() {
    let text = String::from("r#foo");
    println!("{}", text.trim_start_matches("r#"));
    println!("{}", "r#r#bar".trim_start_matches("r#"));
    println!("{}", "plain".trim_start_matches("r#"));
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("trim");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused `trim_start_matches`:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "foo\nbar\nplain\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
