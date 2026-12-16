//! A `mod name;` a macro writes names a file, and that file's items are its own.
//!
//! The item walk reads a module a macro wrote itself, because the parse phase ran
//! before any macro did. It used to parse that text positioned at the invocation —
//! `parse_items` is how an expansion's output is read, and an expansion has no file
//! behind it — so every item in `sub/mod.rs` carried one span, the `root!();` that
//! named it. Spans are this build's item identity: the hoist pairs a body's items
//! with the body that declared them by span, so a `struct` inside one function was
//! paired with whichever body the map reached last and read as `E0422 cannot find
//! struct, variant or union type` (serde_core's `LookForDecimalPoint`).
//!
//! The corpus holds the behaviour (`items/block_item_in_a_macro_module`); these
//! tests hold what a row that passes cannot show: a refusal in that file names the
//! file's own line rather than the invocation's.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What building a crate of two files said, and what it printed.
fn run(name: &str, root: &str, module: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-macro-named-module-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), root).expect("the program");
    std::fs::write(dir.join("sub/mod.rs"), module).expect("the module");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("main.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let binary = out.join("probe");
    let stdout = match binary.exists() {
        true => {
            let ran = Command::new(&binary).output().expect("the program runs");
            String::from_utf8_lossy(&ran.stdout).into_owned()
        }
        false => String::new(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    (stdout, stderr)
}

const ROOT: &str = r#"
macro_rules! root {
    () => {
        mod sub;
    };
}

root!();

fn main() {
    println!("{}", sub::value());
}
"#;

/// A struct declared inside a function, used in an `impl` written beside it in the
/// same block: the shape serde_core's `Display for WithDecimalPoint` writes, in a
/// module a macro named.
#[test]
fn a_block_item_in_a_macro_named_module_resolves() {
    let module = r#"
use std::fmt;

pub struct Value(pub u8);

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Digits {
            seen: usize,
        }
        impl fmt::Write for Digits {
            fn write_str(&mut self, fragment: &str) -> fmt::Result {
                self.seen += fragment.len();
                Ok(())
            }
        }
        let mut digits = Digits { seen: 0 };
        fmt::Write::write_str(&mut digits, "1.5")?;
        write!(formatter, "{}, {} digits", self.0, digits.seen)
    }
}

pub fn value() -> Value {
    Value(1)
}
"#;
    let (stdout, stderr) = run("resolves", ROOT, module);
    assert_eq!(stdout, "1, 3 digits\n", "the program ran: {stderr}");
}

/// A refusal in that file is at that file's line. The span the whole file used to
/// carry was the invocation's, so every diagnostic inside it — including serde_core's
/// `#[inline] on a function` — pointed at the `crate_root!()` that named the module.
#[test]
fn a_refusal_in_a_macro_named_module_names_its_own_line() {
    let module = "pub fn value() -> u8 {\n    let text: u8 = \"one\";\n    text\n}\n";
    let (_, stderr) = run("refuses", ROOT, module);
    assert!(
        stderr.contains("sub/mod.rs:2"),
        "the refusal names the module's own line, not the invocation's: {stderr}"
    );
    assert!(
        !stderr.contains("main.rs:"),
        "no diagnostic points at the `mod` the macro wrote: {stderr}"
    );
}
