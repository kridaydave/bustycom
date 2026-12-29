//! A method's unsolved type parameter is settled from its argument's
//! `IntoIterator<Item = T>` bound after the argument is checked.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn method_associated_iterator_item_settles_type_param() {
    let dir = std::env::temp_dir().join(format!("bustc-assoc-method-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
struct S(Vec<u8>);
impl S {
    fn add<I, T>(&mut self, it: I) where I: IntoIterator<Item = T>, T: Into<u8> {
        for x in it { self.0.push(x.into()); }
    }
}
fn main() {
    let mut s = S(Vec::new());
    s.add([1u8, 2u8]);
    println!("{}", s.0.len());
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
        "the method call compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
}
