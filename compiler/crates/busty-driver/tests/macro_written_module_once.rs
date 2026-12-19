//! A module a macro writes is walked once.
//!
//! `serde_core`'s `crate_root!()` emits `mod private`, whose `private/doc.rs` has
//! four `#[doc(hidden)] #[macro_export] macro_rules!` definitions. Expanding an
//! item-level invocation walked the modules the expansion wrote *and* spliced them
//! back into the list the walk continued over, so every macro such a module wrote
//! was registered twice. For a plain `macro_rules!` that only duplicated an entry;
//! for a `#[macro_export]` one it is rustc's `E0428`, because two exported macros
//! of one name claim the crate root's single slot — which refused `serde_core` and
//! with it `serde`, `serde_json` and `csv`.
//!
//! The test is the whole shape: a `#[macro_use] mod` holding `crate_root!`, the
//! macro emitting two nested modules with an exported macro inside, and a `main`
//! that calls both the macro and the function the module writes.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

const SOURCE: &str = r#"
#[macro_use]
mod crate_root {
    macro_rules! crate_root {
        () => {
            mod private {
                pub mod doc {
                    #[macro_export]
                    macro_rules! made {
                        () => { 7 }
                    }

                    pub fn seven() -> i64 {
                        7
                    }
                }
            }
        };
    }
}

crate_root!();

fn main() {
    println!("{}", made!());
    println!("{}", private::doc::seven());
}
"#;

#[test]
fn an_exported_macro_in_a_module_a_macro_wrote_is_defined_once() {
    let dir = std::env::temp_dir().join(format!("bustc-macro-written-module-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, SOURCE).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "bustc refused the program:\n{stderr}");
    assert!(
        !stderr.contains("is defined multiple times"),
        "the module a macro wrote was walked twice:\n{stderr}"
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n7\n");
}
