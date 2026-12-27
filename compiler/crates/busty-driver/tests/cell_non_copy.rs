use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn cell_new_holds_a_non_copy_value() {
    let dir = std::env::temp_dir().join(format!("bustc-cell-non-copy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("app.rs");
    std::fs::write(
        &file,
        "use std::cell::Cell;\n\
         #[derive(Clone)]\n\
         enum E { None, Some(u64) }\n\
         impl Default for E { fn default() -> Self { E::None } }\n\
         fn main() { let c = Cell::new(E::Some(7)); let v = c.replace(E::None); c.set(v); match c.get() { E::Some(n) => println!(\"{}\", n), E::None => println!(\"none\") } }\n",
    )
    .expect("the program");
    let binary = dir.join("app");
    let out = Command::new(bustc()).arg(&file).arg("-o").arg(&binary).output().expect("bustc runs");
    assert!(out.status.success(), "the program compiles:\n{}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
}
