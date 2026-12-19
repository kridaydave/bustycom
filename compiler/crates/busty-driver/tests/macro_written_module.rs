//! A module a macro wrote is walked once, so a definition inside it is one
//! definition.
//!
//! `#[macro_export]` puts a macro at the crate root's macro namespace whoever wrote
//! it, and two exported macros of one name claim the same root slot — rustc's
//! `E0428`, which this build refuses by name. That rule reads a *registered*
//! definition, so it only holds while the walk registers every item once: the
//! expansion walk descended into a `mod` an arm wrote and the walk that spliced the
//! expansion descended into it again, and a module whose items were visited twice
//! made its `#[macro_export]` macros two definitions of one name. serde_core writes
//! its whole module tree from `crate_root!()` — `mod private;` and the file behind
//! it carry `__private_serialize!` — so 1.0.230 was refused four `E0428`s at
//! `src/private/doc.rs:36` where rustc compiles it.
//!
//! The three acceptances are checked by *running* the program: a crate that builds
//! is not a crate that answers, and the macro has to be callable from the root the
//! export put it in. The refusal is the rule this file must not cost — two written
//! exported macros of one name are still rustc's duplicate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-macro-written-module-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// What building one crate said, and what it printed when it built.
fn run(dir: &Path, files: &[(&str, &str)]) -> (bool, String, String) {
    for (name, body) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("a source directory");
        }
        std::fs::write(path, body).expect("a source file");
    }
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("main.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let binary = out.join("probe");
    let stdout = match binary.exists() {
        true => String::from_utf8_lossy(&Command::new(&binary).output().expect("the program runs").stdout).into_owned(),
        false => String::new(),
    };
    (built.status.success(), stderr, stdout)
}

/// An inline module an arm wrote: the exported macro inside it is the crate root's
/// one, and the root calls it.
#[test]
fn an_exported_macro_in_an_inline_module_an_arm_wrote_is_the_crate_roots() {
    let dir = scratch("inline");
    let (ok, stderr, stdout) = run(
        &dir,
        &[(
            "main.rs",
            r##"
macro_rules! crate_root {
    () => {
        mod private {
            #[doc(hidden)]
            #[macro_export]
            macro_rules! __private_serialize {
                ($value:expr) => {
                    trait Serialize {
                        fn serialize(&self) -> i64 { $value }
                    }
                    impl Serialize for i64 {}
                };
            }
        }
    };
}

crate_root!();

fn main() {
    __private_serialize!(7);
    println!("{}", 5i64.serialize());
}
"##,
        )],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "an exported macro in a module an arm wrote was refused:\n{stderr}");
    assert_eq!(stdout, "7\n", "the root did not reach the exported macro");
}

/// The shape serde_core writes: the arm emits `mod private;`, the file behind it
/// declares `pub mod doc;`, and the macro is exported out of the deeper file.
#[test]
fn an_exported_macro_two_file_modules_below_an_arm_is_defined_once() {
    let dir = scratch("files");
    let (ok, stderr, stdout) = run(
        &dir,
        &[
            (
                "main.rs",
                r##"
macro_rules! crate_root {
    () => {
        mod private;

        pub mod __private {
            pub use crate::private::doc;
        }
    };
}

crate_root!();

fn main() {
    __private_serialize!();
    println!("{}", 6 + 1);
}
"##,
            ),
            ("private/mod.rs", "#[doc(hidden)]\npub mod doc;\n"),
            (
                "private/doc.rs",
                r##"
#[doc(hidden)]
#[macro_export]
macro_rules! __private_serialize {
    () => {};
}
"##,
            ),
        ],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "an exported macro in a file module an arm wrote was refused:\n{stderr}");
    assert_eq!(stdout, "7\n");
}

/// A module written by a plain macro call in the middle of a file is walked once
/// too — the same walk, reached from an arm on a line of its own.
#[test]
fn a_second_item_after_the_expansion_is_registered_once() {
    let dir = scratch("sibling");
    let (ok, stderr, stdout) = run(
        &dir,
        &[(
            "main.rs",
            r##"
macro_rules! shim {
    () => {
        mod shim_module {
            pub fn twice(value: i64) -> i64 { value * 2 }
        }
        #[doc(hidden)]
        #[macro_export]
        macro_rules! __shim {
            () => {};
        }
    };
}

shim!();

fn main() {
    __shim!();
    println!("{}", shim_module::twice(21));
}
"##,
        )],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "a module an arm wrote beside an exported macro was refused:\n{stderr}");
    assert_eq!(stdout, "42\n");
}

/// The rule the fix must not cost: two written `#[macro_export]` macros of one
/// name are rustc's duplicate, and the name is the one it names.
#[test]
fn two_exported_macros_of_one_name_still_refuse() {
    let dir = scratch("duplicate");
    let (ok, stderr, _) = run(
        &dir,
        &[(
            "main.rs",
            r##"
#[macro_export]
macro_rules! twice {
    () => {};
}

#[macro_export]
macro_rules! twice {
    () => {};
}

fn main() {}
"##,
        )],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ok, "two exported macros of one name compiled:\n{stderr}");
    assert!(stderr.contains("E0428"), "rustc's code is E0428:\n{stderr}");
    assert!(
        stderr.contains("the name `twice` is defined multiple times"),
        "the refusal must name the macro:\n{stderr}"
    );
}
