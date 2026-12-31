use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_btreeset_of_a_dependency_derived_ord_type_works() {
    let dir = std::env::temp_dir().join(format!("bustc-btreeset-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Lifetime {
    pub n: u32,
}
"#,
    )
    .expect("the dependency is written out");
    let dep = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2024", "--crate-type", "lib", "--emit=metadata,link", "--out-dir"])
        .arg(&dir)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&dep.stderr);
    assert!(dep.status.success(), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        r#"use std::collections::BTreeSet;
fn main() {
    let a = dep::Lifetime { n: 1 };
    let mut set = BTreeSet::new();
    set.insert(a.clone());
    let ok = set.contains(&a);
    let copy = set.clone();
    let missing: Option<BTreeSet<dep::Lifetime>> = None;
    let empty: BTreeSet<dep::Lifetime> = missing.unwrap_or_default();
    println!("{} {} {}", ok, copy.len(), empty.len());
}
"#,
    )
    .expect("the app is written out");
    let binary = dir.join("app");
    let built = Command::new(bustc())
        .args(["--crate-name", "app", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg("--extern")
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg(dir.join("app.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the app compiles:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true 1 0\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
