//! A closure that matches a field of a captured value: the match reads the
//! discriminant through the capture reference and binding by `ref` does not move.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn closure_match_on_captured_field_reads_without_moving() {
    let dir = std::env::temp_dir().join(format!("bustc-closure-match-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("match.rs");
    std::fs::write(
        &source,
        r#"struct Inner { text: String }
enum Data { Named(Inner), Unit }
struct Item { data: Data }
fn with<F: FnMut(u32)>(mut f: F) { f(0); f(1); }
fn main() {
    let item = Item { data: Data::Named(Inner { text: String::from("x") }) };
    with(|_| {
        match item.data {
            Data::Named(ref inner) => println!("{}", inner.text),
            Data::Unit => println!("unit"),
        }
    });
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("match");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused the closure match:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "x\nx\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
