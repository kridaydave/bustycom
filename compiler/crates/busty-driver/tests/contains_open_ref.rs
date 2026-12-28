//! `contains` on an open `Vec` settles its element from a `&&T` needle.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn contains_on_an_open_vec_settles_a_reference_element() {
    let dir = std::env::temp_dir().join(format!("bustc-contains-open-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
#[derive(PartialEq, Eq)]
struct Id(u32);
fn main() {
    let x = Id(1);
    let mut processed = vec![];
    let mut r_vec = vec![&x];
    while let Some(a) = r_vec.pop() {
        if processed.contains(&a) {
            continue;
        }
        processed.push(a);
    }
    println!("{}", processed.len());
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
        "the open vector contains compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");
}
