//! `as_ref()` on a `&String` resolves through `String: AsRef<str>` once the
//! receiver is read through its reference.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn as_ref_through_a_string_reference_answers_a_str_view() {
    let dir = std::env::temp_dir().join(format!("bustc-string-ref-as-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn merge_lines(lines: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    lines
        .into_iter()
        .map(|s| s.as_ref().trim().to_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn split(lines: &[String]) -> String {
    merge_lines(lines)
}

fn main() {
    let direct = String::from(" hi ");
    let borrowed = &direct;
    let view: &str = borrowed.as_ref();
    println!("{}", view.trim());
    let parts = vec![String::from("a"), String::from(" b ")];
    println!("{}", split(&parts));
}
"#,
    )
    .expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition", "2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "as_ref on &String compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi\na b\n");
}
