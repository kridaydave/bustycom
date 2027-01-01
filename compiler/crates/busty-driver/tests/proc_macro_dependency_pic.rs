//! A library object linked into a proc-macro shared object must reference
//! imported globals (`stderr`) position-independently through the GOT.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-proc-macro-pic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(compiler: &Path, dir: &Path, name: &str, source: &str, extra: &[&str]) -> (bool, String) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the case is written");
    let mut cmd = Command::new(compiler);
    cmd.current_dir(dir).args(["--edition=2024", &format!("--crate-name={name}")]).args(extra).arg(&file);
    let out = cmd.output().expect("bustc runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_library_dependency_of_a_proc_macro_is_position_independent() {
    let dir = scratch();
    let (ok, stderr) = compile(
        &bustc(),
        &dir,
        "dep",
        r#"
pub fn touch(n: usize) -> usize {
    if n == 0 {
        panic!("zero");
    }
    n + 1
}
"#,
        &["--crate-type", "lib", "--emit=metadata,link", "-o", dir.join("libdep.rlib").to_str().unwrap()],
    );
    assert!(ok, "the dependency did not build:\n{stderr}");
    let (ok, stderr) = compile(
        &bustc(),
        &dir,
        "mac",
        r#"
extern crate proc_macro;
use proc_macro::TokenStream;

#[proc_macro_derive(Touch)]
pub fn touch_derive(input: TokenStream) -> TokenStream {
    let n = dep::touch(1);
    if n == 2 {
        input
    } else {
        TokenStream::new()
    }
}
"#,
        &[
            "--crate-type",
            "proc-macro",
            "--extern",
            "dep=./libdep.rlib",
            "-L",
            ".",
            "-o",
            dir.join("libmac.so").to_str().unwrap(),
        ],
    );
    assert!(ok, "the proc-macro crate links against the PIC dependency:\n{stderr}");
    assert!(dir.join("libmac.so").exists(), "the proc-macro shared object was not written");
}
