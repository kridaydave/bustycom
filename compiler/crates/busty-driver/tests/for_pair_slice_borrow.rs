//! A pair `for` head over a borrowed slice binds both fields by reference, so
//! the payload of a non-`Copy` tuple element is not copied out of the slice.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_pair_head_over_a_slice_binds_by_reference() {
    let dir = std::env::temp_dir().join(format!("bustc-for-pair-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
struct Item {
    name: u32,
}

fn takes(item: &Item) -> u32 {
    item.name
}

fn total(fields: &[(u32, Item)]) -> u32 {
    let mut sum = 0u32;
    for (key, item) in fields {
        sum += *key + takes(item);
    }
    sum
}

fn main() {
    let fields = vec![(1u32, Item { name: 2 }), (3u32, Item { name: 4 })];
    println!("{}", total(&fields));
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
        "the pair-head slice loop compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "10\n");
}
