//! A `for` head's bindings are scoped to the loop: a pair head opens a scope
//! per name, and a name it shadows must resolve to the outer local again after
//! the loop rather than to the (never written) loop binding.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_pair_head_shadowing_a_local_leaves_the_outer_one_alone() {
    let dir = std::env::temp_dir().join(format!("bustc-for-head-shadow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let ch = 58u32;
    let empty: Vec<(u32, u32)> = Vec::new();
    for (ch, x) in empty {
        println!("{}", x);
    }
    println!("{}", ch);
    let pair = vec![(1u32, 2u32)];
    for (ch, x) in pair {
        println!("{} {}", ch, x);
    }
    println!("{}", ch);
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
        "the loop compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "58\n1 2\n58\n");
}
