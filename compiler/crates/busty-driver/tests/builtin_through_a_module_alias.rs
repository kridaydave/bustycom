//! The shipped surface reached through a crate's own module alias.
//!
//! serde 1.0.230 wraps its `std` imports in `mod lib { mod core { pub use std::*; }
//! pub use self::core::{clone, convert, default, option, result}; pub use
//! std::vec::Vec; }` and imports what it needs through that alias:
//! `use crate::lib::clone::Clone;`, `use crate::lib::option::Option::{self, None,
//! Some};`, `use crate::lib::Vec;`. The path is the crate's own, but the module it
//! walks to is the shipped one, and each of these shapes answered "ships as a
//! module and `X` is not built in it yet" — the qualifier was compared as the
//! *spelling* the source wrote rather than the module the path resolved to.
//!
//! The three shapes are one question asked three ways: a builtin trait imported by
//! name, an enum imported with `self` beside its variants, and a builtin collection
//! type re-exported out of a shipped module.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-module-alias-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program and run it: `(code, stderr, stdout)`.
fn build_and_run(name: &str, source: &str) -> (Option<i32>, String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    if !built.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return (built.status.code(), stderr, String::new());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (ran.status.code(), stderr, stdout)
}

/// The three shapes serde writes through its `mod lib`: a builtin trait by name, an
/// enum with `self` beside its variants, and the builtin `Vec` re-exported.
#[test]
fn shipped_names_reach_a_crate_through_its_module_alias() {
    let (code, stderr, stdout) = build_and_run(
        "shapes",
        "mod lib {\n\
             mod core { pub use std::*; }\n\
             pub use self::core::{clone, convert, default, option, result};\n\
             pub use std::vec::Vec;\n\
         }\n\
         use crate::lib::clone::Clone;\n\
         use crate::lib::convert::{From, Into};\n\
         use crate::lib::default::Default;\n\
         use crate::lib::option::Option::{self, None, Some};\n\
         use crate::lib::result::Result::{self, Err, Ok};\n\
         use crate::lib::Vec;\n\
         \n\
         #[derive(Clone, Default)]\n\
         struct Marker(u8);\n\
         \n\
         impl From<u8> for Marker {\n\
             fn from(v: u8) -> Marker { Marker(v) }\n\
         }\n\
         \n\
         fn main() {\n\
             let a: Option<Marker> = Some(Marker(3));\n\
             let b: Option<Marker> = None;\n\
             let v: Vec<u8> = Vec::new();\n\
             let d: Marker = Default::default();\n\
             let e: Marker = Into::into(9u8);\n\
             let r: Result<Marker, u8> = Ok(Marker(1));\n\
             println!(\"{} {} {} {} {}\", a.is_some(), b.is_none(), v.len(), d.0, e.clone().0 + match r { Ok(m) => m.0, Err(_) => 0 });\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the imported names resolve through the alias:\n{stderr}");
    assert_eq!(stdout, "true true 0 0 10\n");
}

/// A trait the alias names in an `impl` header — `impl crate::lib::clone::Clone for
/// X` — is the same builtin the import binds, not "a module that ships `Clone`
/// without building it".
#[test]
fn a_trait_the_alias_names_in_an_impl_is_the_builtin() {
    let (code, stderr, stdout) = build_and_run(
        "impl-header",
        "mod lib {\n\
             mod core { pub use std::*; }\n\
             pub use self::core::clone;\n\
         }\n\
         use crate::lib::clone::Clone;\n\
         struct Marker(u8);\n\
         \n\
         impl crate::lib::clone::Clone for Marker {\n\
             fn clone(&self) -> Marker { Marker(self.0 + 1) }\n\
         }\n\
         \n\
         fn main() {\n\
             let m = Marker(4);\n\
             println!(\"{}\", m.clone().0);\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the impl header names the builtin the alias re-exports:\n{stderr}");
    assert_eq!(stdout, "5\n");
}
