//! `&A == &B` forwards to `A: PartialEq<B>`, including through a generic bound.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn referenced_cross_type_comparison_uses_the_implemented_eq() {
    let dir = std::env::temp_dir().join(format!("bustc-cross-ref-eq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
enum KeyType { Pos(usize), Long(String) }
impl PartialEq<usize> for KeyType {
    fn eq(&self, other: &usize) -> bool {
        match self { KeyType::Pos(i) => *i == *other, _ => false }
    }
}
fn lookup<K: ?Sized>(k: &KeyType, key: &K) -> bool where KeyType: PartialEq<K> {
    k == key
}
fn main() {
    let k = KeyType::Pos(3);
    let key: usize = 3;
    println!("{}", &k == &key);
    println!("{}", lookup(&k, &key));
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
        "the cross-type reference comparison compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\ntrue\n");
}
