//! `Iterator::product`: the `sum` reduction one operator over.
//!
//! rustc's `Sum` and `Product` are two traits over the same shape — read the value
//! behind an item, reduce into an accumulator of the item's own type — and they
//! part in one place: the seed. `sum` starts at `0` and `product` at `1`, so a
//! `product` seeded at zero answers `0` for every sequence. That is the wrong
//! answer this file exists to catch, and it is why the empty sequence is a line
//! of its own.
//!
//! Two tests: rustc's bytes on the native encoder and the `BUSTY_BACKEND=llvm`
//! text arm across integers, floats, a `u8` accumulator, a `map` in front of the
//! reduction and the empty sequence; and the refusal a non-number gets, named by
//! the element rather than answered with the accumulator unchanged.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-iter-product-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` with bustc, the LLVM text arm selected when `llvm` is set.
/// Answers the build's stderr and the `probe` binary, or the stderr alone when the
/// build refused.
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

const PRODUCT: &str = r#"fn main() {
    let total: i64 = (1..=6i64).product();
    println!("{}", total);
    let scaled: f64 = vec![1.5, 2.0, 4.0].iter().product();
    println!("{}", scaled);
    let empty: Vec<i32> = vec![];
    let identity: i32 = empty.iter().product();
    println!("{}", identity);
    let bytes: u8 = [2u8, 3, 4].iter().product();
    println!("{}", bytes);
    let mapped: i32 = (1..5).map(|n| n * 2).product();
    println!("{}", mapped);
    let summed: i32 = [4, 9, -3, 7].iter().sum();
    println!("{}", summed);
}
"#;

const PRODUCT_STDOUT: &str = "720\n12\n1\n24\n384\n17\n";

#[test]
fn product_reduces_by_multiplication_on_both_backends() {
    let dir = scratch("reduce");
    let (stderr, binary) = build(&dir, "reduce", PRODUCT, false);
    let Some(binary) = binary else { panic!("this build refused `Iterator::product`, which rustc reads:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        PRODUCT_STDOUT,
        "the native arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "reduce-llvm", PRODUCT, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the
    // accumulator the loop carries, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused `Iterator::product`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        PRODUCT_STDOUT,
        "the LLVM arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `product` over something that is not a number is refused by the element it
/// cannot multiply. rustc refuses the same program with E0277; the words are the
/// part this build owes the reader, because answering `1` would compile a program
/// rustc rejects.
#[test]
fn product_of_a_non_number_refuses_by_name() {
    let dir = scratch("words");
    let source = r#"fn main() {
    let words = vec!["a".to_string(), "b".to_string()];
    let joined: String = words.iter().product();
    println!("{}", joined);
}
"#;
    let (stderr, binary) = build(&dir, "words", source, false);
    assert!(binary.is_none(), "a `product` of `String`s was answered");
    assert!(
        stderr.contains("a `product` of `String`"),
        "the refusal does not name the element:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
