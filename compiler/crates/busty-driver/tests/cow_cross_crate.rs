//! A dependency returning `Cow<str>`: the image names the floor's `Cow` before the
//! floor is classified, so the signature has to settle after the floor exists.
//! Otherwise the caller lowers the return as a scalar and the callee's sret write
//! corrupts the stack.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-cow-cross-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn a_cow_str_return_crosses_the_crate_boundary() {
    let dir = scratch("return");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(
        dir.join("dep.rs"),
        "pub struct Maker;\n\
         impl Maker {\n\
             pub fn new() -> Maker { Maker }\n\
             pub fn borrowed(&self, s: &str) -> std::borrow::Cow<'static, str> { std::borrow::Cow::Borrowed(s) }\n\
             pub fn owned(&self, s: &str) -> std::borrow::Cow<'static, str> { std::borrow::Cow::Owned(String::from(s)) }\n\
         }\n\
         pub fn show(s: &str) -> std::borrow::Cow<'static, str> { std::borrow::Cow::Borrowed(s) }\n",
    )
    .expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    std::fs::write(
        dir.join("app.rs"),
        "fn main() {\n\
             let a = dep::show(\"borrowed\");\n\
             println!(\"{}\", a);\n\
             let m = dep::Maker::new();\n\
             let b = m.borrowed(\"method\");\n\
             println!(\"{}\", b);\n\
             let c = m.owned(\"owned\");\n\
             println!(\"{}\", c);\n\
         }\n",
    )
    .expect("the app");
    let dep_extern = format!("dep={}", out.join("libdep.rlib").display());
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--emit=link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "--extern".as_ref(),
        dep_extern.as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the app compiles:\n{stderr}");
    let output = Command::new(out.join("app")).output().expect("the app runs");
    assert!(output.status.success(), "the app exits cleanly");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "borrowed\nmethod\nowned\n");
    let _ = std::fs::remove_dir_all(&dir);
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}
