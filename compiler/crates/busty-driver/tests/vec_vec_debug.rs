//! `{:?}` on a `Vec<Vec<T>>` formats each inner vector through its shared view.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn debug_formats_a_vector_of_vectors() {
    let dir = std::env::temp_dir().join(format!("bustc-vec-vec-debug-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
#[derive(Debug)]
struct Id(u32);
fn main() {
    let v: Vec<Vec<Id>> = vec![vec![Id(1)], vec![Id(2), Id(3)]];
    println!("{:?}", v);
    println!("{}", v.len());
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
        "the nested vector Debug compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[[Id(1)], [Id(2), Id(3)]]\n2\n");
}
