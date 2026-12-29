//! `filter_map` over a tuple reference yields `&char`, and `copied` infers the payload.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn copied_consumes_a_reference_char_from_filter_map() {
    let dir = std::env::temp_dir().join(format!("bustc-copied-char-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn f(v: &Vec<(char, bool)>) -> Vec<char> {
    v.iter().filter_map(|(c, v)| if *v { Some(c) } else { None }).copied().collect()
}
fn main() {
    let v = vec![('a', true), ('b', false)];
    println!("{}", f(&v)[0]);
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
        "the copied chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "a\n");
}
