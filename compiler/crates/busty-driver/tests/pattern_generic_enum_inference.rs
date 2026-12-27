use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_nested_enum_pattern_settles_an_open_generic_return() {
    let dir = std::env::temp_dir().join(format!("bustc-pattern-infer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("app.rs");
    std::fs::write(
        &file,
        "struct A { x: u64 }\n\
         enum Lit { Str(A), Int(u64) }\n\
         fn parse<T>() -> Result<T, u64> { Err(0) }\n\
         fn f() -> u64 { match parse() { Ok(Lit::Str(a)) => a.x, Ok(Lit::Int(i)) => i, _ => 0 } }\n\
         fn main() { println!(\"{}\", f()); }\n",
    )
    .expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "0\n");
}
