//! `Vec<T>::extend` over references copies `Copy` elements, matching rustc's
//! `Extend<&T> for Vec<T>` rather than refusing `&u32` against `u32`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-vec-extend-ref-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run_program(name: &str, src: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, src).expect("the program");
    let binary = dir.join("probe");
    let out = Command::new(bustc())
        .args(["--edition=2024", "-o"])
        .arg(&binary)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    assert!(out.status.success(), "{name}: {}\n{}", String::from_utf8_lossy(&out.stderr), src);
    let ran = Command::new(&binary).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn vec_extend_copies_reference_elements() {
    let out = run_program(
        "array-iter",
        "fn main() {\n\
            let mut c: Vec<u32> = Vec::new();\n\
            c.extend([5u32, 6].iter());\n\
            println!(\"{:?}\", c);\n\
        }\n",
    );
    assert_eq!(out, "[5, 6]\n");
}

#[test]
fn vec_extend_copies_reference_elements_from_a_slice() {
    let out = run_program(
        "slice-iter",
        "fn add(c: &mut Vec<u32>, xs: &[u32]) {\n\
            c.extend(xs.iter());\n\
        }\n\
        fn main() {\n\
            let mut c: Vec<u32> = Vec::new();\n\
            add(&mut c, &[7u32, 8]);\n\
            println!(\"{:?}\", c);\n\
        }\n",
    );
    assert_eq!(out, "[7, 8]\n");
}
