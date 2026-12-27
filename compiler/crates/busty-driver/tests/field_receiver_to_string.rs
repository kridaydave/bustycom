use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn to_string_on_a_field_behind_self_borrows() {
    let dir = std::env::temp_dir().join(format!("bustc-field-to-string-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("app.rs");
    std::fs::write(
        &file,
        "struct R { token: String }\n\
         struct S { r: R }\n\
         impl S { fn value(&self) -> String { self.r.token.to_string() } }\n\
         fn main() { let s = S { r: R { token: \"x\".to_string() } }; println!(\"{}\", s.value()); }\n",
    )
    .expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "x\n");
}
