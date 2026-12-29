//! `min_by_key`/`max_by_key` over a sequence iterator select by the key closure.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn min_by_key_keeps_the_smallest_key() {
    let dir = std::env::temp_dir().join(format!("bustc-min-by-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let xs = vec![("a", 2), ("b", 1), ("c", 3)];
    let m = xs.iter().min_by_key(|x| x.1);
    match m { Some(v) => println!("{}", v.0), None => println!("none") }
    let x = xs.iter().max_by_key(|x| x.1);
    match x { Some(v) => println!("{}", v.0), None => println!("none") }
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
        "min_by_key compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "b\nc\n");
}
