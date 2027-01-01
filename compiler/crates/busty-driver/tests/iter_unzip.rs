//! `Iterator::unzip` splits a chain of pairs into two vectors, including a chain
//! over `cloned` pairs.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn unzip_splits_a_chain_of_pairs_into_two_vectors() {
    let dir = std::env::temp_dir().join(format!("bustc-iter-unzip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let pairs = vec![(1u32, "a"), (2u32, "b")];
    let (nums, names): (Vec<u32>, Vec<&str>) = pairs.iter().cloned().unzip();
    println!("{} {} {} {}", nums.len(), names.len(), nums[1], names[0]);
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
        "the unzip chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2 2 2 a\n");
}
