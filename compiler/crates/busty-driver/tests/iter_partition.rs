//! `Iterator::partition` splits a chain into two vectors by its predicate,
//! including a chain over a `filter_map` whose item is a tuple.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn partition_splits_a_chain_into_two_vectors() {
    let dir = std::env::temp_dir().join(format!("bustc-iter-partition-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
struct Entry {
    keep: bool,
    id: u32,
}

fn main() {
    let (even, odd): (Vec<u32>, Vec<u32>) = (0..7u32).partition(|x| *x % 2 == 0);
    println!("{} {} {} {}", even.len(), odd.len(), even[0], odd[2]);

    let source = vec![(1u32, Entry { keep: true, id: 10 }), (2u32, Entry { keep: false, id: 20 })];
    let (yes, no): (Vec<(&u32, &Entry)>, Vec<(&u32, &Entry)>) = source
        .iter()
        .filter_map(|(key, entry)| Some((key, entry)))
        .partition(|(_, entry)| entry.keep);
    println!("{} {} {} {}", yes.len(), no.len(), yes[0].1.id, no[0].1.id);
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
        "the partition chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "4 3 0 5\n1 1 10 20\n");
}
