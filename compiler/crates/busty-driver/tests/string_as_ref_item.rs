use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn string_as_ref_is_a_function_item() {
    let dir = std::env::temp_dir().join(format!("bustc-string-as-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let src = dir.join("main.rs");
    std::fs::write(
        &src,
        r#"fn main() {
    let v: Option<String> = Some(String::from("x"));
    let r: Option<&str> = v.as_ref().map(String::as_ref);
    println!("{:?}", r);
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("app");
    let built = Command::new(bustc())
        .args(["--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
        .arg(&binary)
        .arg(&src)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the program compiles:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Some(\"x\")\n", "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
