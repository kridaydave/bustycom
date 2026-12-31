//! A concrete `Type::from` associated function used as a value must choose the
//! `From` impl whose signature fits the position.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn from_fn_item_selects_by_expected_signature() {
    let dir = std::env::temp_dir().join(format!("bustc-from-fn-item-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("from.rs");
    std::fs::write(
        &source,
        r#"struct Name(u32);
impl From<&'static str> for Name {
    fn from(s: &'static str) -> Name { Name(s.len() as u32) }
}
impl From<u32> for Name {
    fn from(n: u32) -> Name { Name(n) }
}
fn main() {
    let x: Option<&'static str> = Some("abc");
    let n = x.map(Name::from).unwrap();
    println!("{}", n.0);
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("from");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused the from item:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
