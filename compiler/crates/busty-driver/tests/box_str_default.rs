use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn box_str_default_is_an_empty_boxed_string() {
    let dir = std::env::temp_dir().join(format!("bustc-box-str-default-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("app.rs");
    std::fs::write(
        &file,
        "fn main() { let b: Box<str> = Box::<str>::default(); println!(\"{} [{}]\", b.len(), &*b); }\n",
    )
    .expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "0 []\n");
}

#[test]
fn string_from_a_boxed_str_copies_its_text() {
    let dir = std::env::temp_dir().join(format!("bustc-string-from-box-str-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("app.rs");
    std::fs::write(&file, "fn main() { let b: Box<str> = Box::from(\"hi\"); let s = String::from(b); println!(\"[{}]\", s); }\n")
        .expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[hi]\n");
}
