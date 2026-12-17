//! A **closure** in a `str` pattern position: the `P: Pattern` bound rustc
//! implements for any `FnMut(char) -> bool`.
//!
//! `proc-macro2` 1.0.107 writes it at `src/fallback.rs:1219` —
//! `chars.as_str().starts_with(|next| '0' <= next && next <= '7')` — and this
//! build refused it with `E0308 expected &str, found a closure`, because the
//! pattern position only knew text. A closure there is not a coercion at all: it
//! is a second implementation of `Pattern`, and the three byte-wise tests decode
//! the boundary `char` (or every char, for `contains`) and ask the predicate.
//!
//! Both answers are pinned on both backends because the two failure modes are
//! different: `ends_with` walks back over continuation bytes to the scalar that
//! starts the last char — a wrong walk lands mid-scalar — and `contains` advances
//! by the decoded char's own width, where a wrong width loops forever or skips
//! characters. The capturing case is here too: rustc takes it, since a capturing
//! closure is still `FnMut(char) -> bool`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-str-predicate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` with bustc, the LLVM text arm selected when `llvm` is set.
/// Answers the build's stderr and the `probe` binary, or the stderr alone when the
/// build refused. `current_dir` is the scratch directory: the compiler writes its
/// object scratch beside the working directory, and two of these run in one process.
fn build(dir: &Path, name: &str, source: &str, llvm: bool) -> (String, Option<PathBuf>) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the program is written out");
    let out = dir.join(format!("{name}-out"));
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .current_dir(dir);
    if llvm {
        command.env("BUSTY_BACKEND", "llvm");
    }
    let built = command.output().expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    if built.status.success() {
        (stderr, Some(out.join("probe")))
    } else {
        (stderr, None)
    }
}

/// `proc-macro2`'s own line, the inferred (unannotated) parameter it writes, the
/// wide and empty texts, and a predicate that captured a local.
const PREDICATE: &str = r#"fn main() {
    let s = "01234abc";
    println!("{}", s.starts_with(|next| '0' <= next && next <= '7'));
    println!("{}", s.ends_with(|c: char| c.is_ascii_digit()));
    println!("{}", s.contains(|c: char| c == 'c'));
    println!("{}", s.contains(|c: char| c == 'z'));
    println!("{}", "".starts_with(|c: char| true));
    println!("{}", "".ends_with(|c: char| true));
    println!("{}", "".contains(|c: char| true));
    let wide = "é ü 漢";
    println!("{}", wide.starts_with(|c: char| c == 'é'));
    println!("{}", wide.ends_with(|c: char| c == '漢'));
    let needle = 'ü';
    println!("{}", wide.contains(|c: char| c == needle));
    println!("{}", "aaé".ends_with(|c: char| c == 'é'));
    println!("{}", wide.contains(|c: char| c.is_ascii()));
}
"#;

const PREDICATE_STDOUT: &str = "true\nfalse\ntrue\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\n";

fn prints_rustc_bytes(llvm: bool) {
    let dir = scratch(if llvm { "llvm" } else { "native" });
    let (stderr, binary) = build(&dir, "predicate", PREDICATE, llvm);
    // The LLVM arm needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the
    // predicate, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = match binary {
        Some(binary) => binary,
        None => panic!("this build refused a closure in a `str` pattern position:\n{stderr}"),
    };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        PREDICATE_STDOUT,
        "the arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_closure_pattern_prints_rustc_bytes_native() {
    prints_rustc_bytes(false);
}

#[test]
fn a_closure_pattern_prints_rustc_bytes_llvm() {
    prints_rustc_bytes(true);
}
