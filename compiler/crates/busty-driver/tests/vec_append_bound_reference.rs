use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-append-ref-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn vec_append_takes_a_bound_mutable_reference() {
    let dir = scratch("runs");
    let source = "\
struct A { n: u64 }
struct F { attrs: Vec<A> }
fn take(v: &mut Vec<A>) { v.push(A { n: 1 }); }
fn main() {
    let mut attrs: Vec<A> = Vec::new();
    let mut f = F { attrs: Vec::new() };
    let other = &mut f.attrs;
    take(other);
    attrs.append(other);
    println!(\"{}\", attrs.len());
}
";
    let file = dir.join("app.rs");
    std::fs::write(&file, source).expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");
}
