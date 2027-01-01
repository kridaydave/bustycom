//! `Iterator::skip_while` drops the leading run matching its predicate and keeps
//! the rest, predicate no longer called once it turns false.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn skip_while_drops_the_leading_matching_run() {
    let dir = std::env::temp_dir().join(format!("bustc-skip-while-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let v = vec![1u32, 2, 3, 1, 4];
    let rest: Vec<&u32> = v.iter().skip_while(|x| **x < 3).collect();
    println!("{} {} {}", rest.len(), *rest[0], *rest[2]);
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
        "the skip_while chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3 3 4\n");
}
