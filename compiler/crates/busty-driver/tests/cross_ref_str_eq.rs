//! `&A == &&str` forwards to `A: PartialEq<&str>` (clap's `KeyType` key lookup).

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn referenced_str_comparison_uses_implemented_partial_eq() {
    let dir = std::env::temp_dir().join(format!("bustc-cross-str-eq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
enum KeyType { Long(String) }
impl PartialEq<&str> for KeyType {
    fn eq(&self, rhs: &&str) -> bool {
        match self { KeyType::Long(l) => l == rhs }
    }
}
fn lookup<K: ?Sized>(k: &KeyType, key: &K) -> bool where KeyType: PartialEq<K> { k == key }
fn main() {
    let k = KeyType::Long(String::from("help"));
    let s = "help";
    println!("{}", lookup(&k, &s));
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
        "the comparison compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\n");
}
