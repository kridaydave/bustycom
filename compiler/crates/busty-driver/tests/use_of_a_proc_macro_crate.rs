//! A `use` that names a proc-macro crate's root or one of its macros.
//!
//! `clap` writes `pub use clap_derive::{self, Args, Parser, Subcommand, ValueEnum};`
//! and met `unresolved import clap_derive::self` because a proc-macro `--extern`
//! was in no extern prelude here: its dylib carries no metadata image, so no root
//! existed for `{self}` to bind and no macro name for the group's leaves.
//!
//! The crate is built by the real `rustc` — a proc macro is a separate compilation
//! unit — and the consumer by `bustc`, exactly as the derive tests build theirs.
//! The working derive is invoked through the imported name, so the test proves the
//! import resolved and was not merely accepted: expansion had to find the macro.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn host_binary() -> PathBuf {
    let exe = bustc();
    let dir = exe.parent().expect("the compiler's directory");
    let candidate = dir.join("busty-macro-host");
    if candidate.is_file() {
        return candidate;
    }
    let workspace = common::repo_root().join("compiler");
    let build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["build", "--quiet", "-p", "busty-macro-host"])
        .current_dir(&workspace)
        .status()
        .expect("cargo builds the host");
    assert!(build.success(), "building busty-macro-host failed");
    candidate
}

fn compile(name: &str, source: &str) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("bustc-proc-macro-use-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("out")).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("a source file");
    Command::new(bustc())
        .args(["--crate-name", "use_case", "--edition=2024", "--crate-type", "bin"])
        .arg(format!("--out-dir={}", dir.join("out").display()))
        .arg("-C")
        .arg("extra-filename=-x")
        .arg("--extern")
        .arg(format!("hello_derive={}", common::fixture().display()))
        .env("BUSTY_MACRO_HOST", host_binary())
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

#[test]
fn a_use_group_names_the_crate_root_and_its_macros() {
    let build = compile(
        "group",
        "use hello_derive::{self, Greeting};\n\n#[derive(Greeting)]\nstruct Greeter;\n",
    );
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(build.status.success(), "the build failed:\n{stderr}");
    let binary = std::env::temp_dir()
        .join(format!("bustc-proc-macro-use-{}-group/out/use_case-x", std::process::id()));
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Greeter\n");
}

#[test]
fn a_name_the_dylib_does_not_declare_is_still_unresolved() {
    let build = compile("missing", "use hello_derive::NotDeclared;\n\nfn main() {}\n");
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(!build.status.success(), "a name the dylib does not declare compiled:\n{stderr}");
    assert!(stderr.contains("E0432"), "with rustc's code for the missing macro:\n{stderr}");
}
