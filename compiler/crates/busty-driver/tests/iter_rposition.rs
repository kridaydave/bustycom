//! `Iterator::rposition`: the last matching item's index, not the first.
//!
//! The forward walk has to keep scanning after a hit so a later match can replace
//! it; this test checks a borrowed slice, an empty sequence and a mapped range.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn rposition_returns_the_last_matching_index() {
    let dir = std::env::temp_dir().join(format!("bustc-iter-rposition-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("rposition.rs");
    std::fs::write(
        &source,
        r#"fn main() {
    let v = vec![1u32, 2, 3, 4];
    println!("{:?}", v.iter().rposition(|x| *x % 2 == 0));
    let empty: Vec<u32> = vec![];
    println!("{:?}", empty.iter().rposition(|x| *x == 1));
    let mapped = (0..6).map(|x| x * 2).rposition(|x| x % 4 == 0);
    println!("{:?}", mapped);
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("rposition");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused `rposition`:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Some(3)\nNone\nSome(4)\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
