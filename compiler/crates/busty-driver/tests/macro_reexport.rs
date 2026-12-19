//! The record that carries a **shipped macro re-exported out of a dependency**:
//! `pub use alloc::format;` inside a module, `pub use core::{concat, format_args,
//! stringify};`, and `pub use alloc::format as fmt;` under another name.
//!
//! anyhow writes exactly these in `pub mod __private`, and its `bail!` and
//! `anyhow!` expand to `$crate::__private::format_args!` / `format!`. A `macro`
//! record carries `#[macro_export]` names at the crate root and nothing else, so
//! until `macro-reexport` the path was a record the image did not have and
//! expansion stopped on it.
//!
//! Every acceptance here is checked by *running* the consumer, and the shapes that
//! must not move are checked too: a `#[macro_export]` name still expands, a path
//! naming no macro still refuses in the path's own words, and a re-exported
//! **type** still binds through the `reexport` record it always did.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    // The process id alone is not unique across the containers CI runs at once, so
    // the nanos are part of the name (`cargo_plumbing.rs` documents the collision).
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-macro-reexport-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(args: &[&str], source: &Path, dir: &Path) -> (bool, String) {
    let built = Command::new(bustc())
        .args(["--edition=2021"])
        .args(args)
        .arg("--out-dir")
        .arg(dir)
        .arg(source)
        .output()
        .expect("the compiler runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// A library crate holding `body`, answering its archive path.
fn library(dir: &Path, name: &str, body: &str) -> PathBuf {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, body).expect("the library source");
    let args = ["--crate-name", name, "--crate-type", "lib", "--emit=link,metadata"];
    let (ok, stderr) = compile(&args, &file, dir);
    assert!(ok, "the library `{name}` did not build:\n{stderr}");
    let archive = dir.join(format!("lib{name}.rlib"));
    assert!(archive.is_file(), "the library `{name}` wrote no archive");
    archive
}

/// A binary against `externs`, as `(built, stderr)`.
fn binary(dir: &Path, name: &str, source: &str, externs: &[(&str, &Path)]) -> (bool, String) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the program");
    let mut args: Vec<String> = vec!["--crate-name".into(), name.into(), "--crate-type".into(), "bin".into(), "--emit=link".into()];
    for (crate_name, path) in externs {
        args.push("--extern".into());
        args.push(format!("{crate_name}={}", path.display()));
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    compile(&borrowed, &file, dir)
}

/// Build the binary and run it: its stdout, or a panic carrying the refusal.
fn run_program(dir: &Path, name: &str, source: &str, externs: &[(&str, &Path)]) -> String {
    let (ok, stderr) = binary(dir, name, source, externs);
    assert!(ok, "the program did not build:\n{stderr}");
    let ran = Command::new(dir.join(name)).output().expect("the program runs");
    assert!(ran.status.success(), "the program exited {:?}:\n{}", ran.status.code(), String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// A dependency that re-exports shipped macros the way anyhow's `__private` does.
const RE_EXPORTS: &str = "\
extern crate alloc;
extern crate core;

#[macro_export]
macro_rules! exported_one { () => { 11 } }

pub mod tools {
    pub use alloc::format;
    pub use core::concat;
    pub use core::result::Result;
}

pub use alloc::format_args;
";

/// `pub use alloc::format;` inside a module is a path a dependent expands — the
/// shape `bail!` writes as `$crate::__private::format_args!`.
#[test]
fn a_macro_reexported_out_of_a_module_expands_by_path() {
    let dir = scratch("module-path");
    let lib = library(&dir, "dep", RE_EXPORTS);
    let out = run_program(
        &dir,
        "app",
        "fn main() {\n\
             println!(\"{}\", dep::tools::format!(\"v={}\", 7));\n\
             println!(\"{}\", dep::tools::concat!(\"a\", \"b\"));\n\
         }\n",
        &[("dep", &lib)],
    );
    assert_eq!(out, "v=7\nab\n", "the re-exported macros expand as the shipped ones");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same macro re-exported at the **crate root** is the same record with a
/// one-segment path: `pub use alloc::format_args;` makes `dep::format_args!` a
/// path, and a `use` of it binds the name the way a `#[macro_export]` one does.
#[test]
fn a_macro_reexported_at_the_crate_root_expands_by_path_and_through_a_use() {
    let dir = scratch("root-path");
    let lib = library(&dir, "dep", RE_EXPORTS);
    let out = run_program(
        &dir,
        "app",
        "use dep::format_args;\n\
         fn render(a: core::fmt::Arguments) -> usize {\n\
             match a.as_str() {\n        Some(text) => text.len(),\n        None => 0,\n    }\n}\n\
         fn main() {\n\
             println!(\"{}\", render(format_args!(\"abcd\")));\n\
             println!(\"{}\", render(dep::format_args!(\"abc\")));\n\
         }\n",
        &[("dep", &lib)],
    );
    assert_eq!(out, "4\n3\n", "the imported name and the path both expand to `format_args`");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A re-export that **renamed** the macro records both names: the path a dependent
/// writes is the alias, and the macro it expands as is the shipped one. Both
/// spellings are pinned — the path, and the `use` a re-export has no arms for —
/// because the path worked first and the import did not, and half a mechanism
/// reads as a whole one until someone writes the other spelling.
#[test]
fn a_renamed_macro_reexport_expands_as_the_macro_it_renamed() {
    let dir = scratch("aliased");
    let lib = library(
        &dir,
        "dep",
        "extern crate alloc;\n\
         pub mod tools {\n    pub use alloc::format as fmt;\n}\n",
    );
    assert_eq!(
        run_program(&dir, "app", "fn main() { println!(\"{}\", dep::tools::fmt!(\"n={}\", 2)); }\n", &[("dep", &lib)]),
        "n=2\n",
        "the alias expands as `format!` by path"
    );
    assert_eq!(
        run_program(
            &dir,
            "imported",
            "use dep::tools::fmt;\nfn main() { println!(\"{}\", fmt!(\"n={}\", 3)); }\n",
            &[("dep", &lib)]
        ),
        "n=3\n",
        "and through a `use`, which binds a name with no arms of its own"
    );
    assert_eq!(
        run_program(
            &dir,
            "imported_as",
            "use dep::tools::fmt as paste;\nfn main() { println!(\"{}\", paste!(\"n={}\", 4)); }\n",
            &[("dep", &lib)]
        ),
        "n=4\n",
        "a `use ... as` binds the renamed name to the shipped macro"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The guards. A `#[macro_export]` name is the record that already worked, and a
/// path naming a macro the image does not carry keeps the refusal that names the
/// path the source wrote.
#[test]
fn an_exported_macro_still_expands_and_an_unknown_path_still_refuses_by_name() {
    let dir = scratch("guards");
    let lib = library(&dir, "dep", RE_EXPORTS);
    assert_eq!(
        run_program(&dir, "app", "fn main() { println!(\"{}\", dep::exported_one!()); }\n", &[("dep", &lib)]),
        "11\n",
        "a `#[macro_export]` macro is untouched"
    );
    let (ok, stderr) = binary(&dir, "nope", "fn main() { dep::tools::nope!(\"x\"); }\n", &[("dep", &lib)]);
    assert!(!ok, "a macro the image does not carry is refused:\n{stderr}");
    assert!(
        stderr.contains("the macro path `dep::tools::nope!` is not expanded in this build"),
        "the refusal names the path the source wrote:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A re-export of a **type** is not this record and does not move: it crosses as the
/// `reexport` with an absolute target that `pub use core::result::Result;` always
/// wrote, and a dependent still names it through the path.
#[test]
fn a_reexported_type_still_binds_through_the_reexport_record() {
    let dir = scratch("type");
    let lib = library(&dir, "dep", RE_EXPORTS);
    let out = run_program(
        &dir,
        "app",
        "fn half(x: dep::tools::Result<u8, u8>) -> u8 {\n\
             match x {\n        Ok(v) => v / 2,\n        Err(e) => e,\n    }\n}\n\
         fn main() { println!(\"{}\", half(Ok(9))); }\n",
        &[("dep", &lib)],
    );
    assert_eq!(out, "4\n", "a re-exported shipped type is still nameable and usable");
    let _ = std::fs::remove_dir_all(&dir);
}
