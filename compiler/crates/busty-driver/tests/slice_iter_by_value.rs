//! A `std::slice::Iter` passed by value to a dependency function must keep its
//! full layout across the crate boundary. The dependency's signature names
//! `core::slice::Iter<i64>`; external images are read before the prelude's
//! generic templates have their parameter rows, so that signature and a struct
//! field naming the same type are settled after the prelude is classified.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_slice_iter_passed_by_value_to_a_dependency_runs() {
    let dir = std::env::temp_dir().join(format!("bustc-slice-iter-value-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).expect("a scratch directory");
    std::fs::write(
        dir.join("dep2.rs"),
        "pub fn count(it: std::slice::Iter<'_, i64>) -> usize { it.len() }\n\
         pub fn byref(it: &std::slice::Iter<'_, i64>) -> usize { it.len() }\n\
         pub fn local() -> usize { let v = vec![1i64, 2, 3]; v.iter().len() }\n\
         pub struct Wrapper<'a>(pub std::slice::Iter<'a, i64>);\n\
         pub fn wrapped(w: Wrapper<'_>) -> usize { w.0.len() }\n",
    )
    .expect("the dependency source");
    std::fs::write(
        dir.join("app3.rs"),
        "fn main() {\n\
             let v = vec![1i64, 2, 3];\n\
             println!(\"count {}\", dep2::count(v.iter()));\n\
             let it = v.iter();\n\
             println!(\"wrapped {}\", dep2::wrapped(dep2::Wrapper(v.iter())));\n\
             println!(\"byref {}\", dep2::byref(&it));\n\
             println!(\"local {}\", dep2::local());\n\
         }\n",
    )
    .expect("the application source");
    let tdir = dir.join("tmp");
    let dep = Command::new(bustc())
        .args(["--crate-name", "dep2", "--edition", "2024", "--crate-type", "lib", "--emit=metadata,link", "--out-dir"])
        .arg(dir.join("p2"))
        .arg(dir.join("dep2.rs"))
        .env("TMPDIR", &tdir)
        .output()
        .expect("the dependency builds");
    assert!(dep.status.success(), "the dependency compiles:\n{}", String::from_utf8_lossy(&dep.stderr));
    let app = Command::new(bustc())
        .args(["--edition", "2024", "--extern"])
        .arg(format!("dep2={}", dir.join("p2/libdep2.rlib").display()))
        .arg("-L")
        .arg(format!("dependency={}", dir.join("p2").display()))
        .arg(dir.join("app3.rs"))
        .arg("-o")
        .arg(dir.join("app3"))
        .env("TMPDIR", &tdir)
        .output()
        .expect("the application builds");
    assert!(app.status.success(), "the application compiles:\n{}", String::from_utf8_lossy(&app.stderr));
    let ran = Command::new(dir.join("app3")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ran.status.code(), Some(0), "the program exits cleanly:\n{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "count 3\nwrapped 3\nbyref 3\nlocal 3\n"
    );
}
