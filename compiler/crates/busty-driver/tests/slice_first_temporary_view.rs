//! `first`/`last` on a sequence a statement built as a **value**: the view a
//! method hands back, as `proc-macro2` 1.0.107 writes it.
//!
//! `Literal::byte_string` (`src/fallback.rs:1101`) walks a `slice::Iter` with
//! `while let Some(&b) = bytes.next()` and asks `bytes.as_slice().first()` for the
//! byte after a NUL. `as_slice` answers `&[u8]` — the pair of words `get` reads but
//! not a place — and master refused it with "a `first` of a sequence that is not a
//! place". Copying that pair into the statement's slot copies the *view* and never
//! makes a second owner of the buffer, which is the read-context split
//! `std::ops::Index` needed for an output that owns no buffer.
//!
//! Two tests, and the pair is the point. The first pins rustc's bytes on both
//! backends: the native encoder and the `BUSTY_BACKEND=llvm` text arm read the
//! statement's slot and must agree, because a slot the lowering mishandles shows up
//! as a dangling element address rather than as a wrong number. The second pins the
//! shape that must still refuse — a sequence whose *elements* the statement built —
//! by name, since the answer there would borrow storage the statement frees.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-slice-temporary-{}-{name}", std::process::id()));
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

/// The shapes `proc-macro2` writes, and the two ends beside them: a view off a
/// stepped `slice::Iter` (`as_slice`), a view off a `&str` (`as_bytes`), the empty
/// view's `None` at both ends, a `match` over the answer, and `chars().last()`.
const TEMPORARY_VIEW: &str = r#"fn main() {
    let bytes = [0u8, 55, 66];
    let mut it = bytes.iter();
    it.next();
    println!("{:?} {:?}", it.as_slice().first(), it.as_slice().last());
    println!("{:?} {:?}", "abcd".as_bytes().first(), "abcd".as_bytes().last());
    match "z".as_bytes().first() {
        Some(b) => println!("first byte {}", b),
        None => println!("none"),
    }
    println!("{:?}", "".as_bytes().first());
    println!("{:?}", "".as_bytes().last());
    println!("{:?}", "héllo".chars().last());
}
"#;

const TEMPORARY_VIEW_STDOUT: &str = "Some(55) Some(66)\nSome(97) Some(100)\nfirst byte 122\nNone\nNone\nSome('o')\n";

#[test]
fn first_and_last_read_a_view_a_statement_built() {
    let dir = scratch("view");
    let (stderr, binary) = build(&dir, "view", TEMPORARY_VIEW, false);
    let Some(binary) = binary else {
        panic!("this build refused a view's `first`/`last`, which rustc reads:\n{stderr}")
    };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        TEMPORARY_VIEW_STDOUT,
        "the native arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "view-llvm", TEMPORARY_VIEW, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the slot the
    // lowering made, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused a view's `first`/`last`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        TEMPORARY_VIEW_STDOUT,
        "the LLVM arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sequence whose *elements* the statement built is not this surface: the slot
/// holds the bytes themselves, so the element address would outlive the storage.
/// rustc refuses the bound form with E0716, and this build names the shape.
#[test]
fn first_on_a_sequence_a_statement_built_refuses_by_name() {
    let dir = scratch("owned");
    let source = r#"fn main() {
    println!("{:?}", [1u8, 2].first());
    println!("{}", 15);
}
"#;
    let (stderr, binary) = build(&dir, "owned", source, false);
    assert!(binary.is_none(), "a sequence the statement built was read as if it were a view");
    assert!(
        stderr.contains("a `first` of a sequence that is not a place"),
        "the refusal does not name the shape:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
