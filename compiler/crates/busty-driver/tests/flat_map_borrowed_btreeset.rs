//! `flat_map` over a closure that answers a borrowed `BTreeSet` walks the set
//! in key order without treating the chain's materialised slots as the owner of
//! the references it hands on.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_flat_map_over_a_borrowed_btreeset_walks_its_elements() {
    let dir = std::env::temp_dir().join(format!("bustc-flatmap-set-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::collections::BTreeSet;
use std::string::String;
struct V { a: BTreeSet<String> }
fn main() {
    let mut a = BTreeSet::new();
    a.insert(String::from("x"));
    let mut b = BTreeSet::new();
    b.insert(String::from("y"));
    let v = vec![V { a }, V { a: b }];
    let it = v.iter().enumerate().filter(|(_, x)| x.a.len() > 0);
    let out: Vec<usize> = it.clone().flat_map(|(_, x)| &x.a).map(|s| s.len()).collect();
    print!("{}", out.len());
    for i in &out { print!(" {}", i); }
    println!();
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
        "the borrowed BTreeSet flat_map compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2 1 1\n");
}
