//! `Option<&T>` equality compares the referenced values through `T`'s own
//! `PartialEq`, not by address.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn option_of_reference_compares_the_referent() {
    let dir = std::env::temp_dir().join(format!("bustc-option-ref-eq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
#[derive(PartialEq, Eq)]
struct Id(u32);
fn main() {
    let a = Id(7);
    let b = Id(7);
    let c = Id(8);
    println!("{}", Some(&a) == Some(&b));
    println!("{}", Some(&a) != Some(&c));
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
        "Option<&T> equality compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\ntrue\n");
}
