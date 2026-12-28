//! A `&[T]` passed to a generic `I: IntoIterator` parameter must satisfy the
//! bound through `core::slice::Iter`, as rustc's `IntoIterator for &[T]` does.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-slice-into-iter-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn a_slice_reference_satisfies_into_iterator() {
    let dir = scratch("bound");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn count<I: IntoIterator>(items: I) -> u32 {
    let mut n = 0;
    for _ in items {
        n += 1;
    }
    n
}

fn main() {
    let values: Vec<u32> = vec![1, 2, 3];
    let slice: &[u32] = &values;
    println!("{}", count(slice));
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
        "the slice bound compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
}
