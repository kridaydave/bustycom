//! The `mod` file chain bound, pinned so the number cannot move silently.
//!
//! `MAX_MODULE_DEPTH` is a divergence from rustc — a 66-file chain is ordinary code
//! that rustc builds — so the divergence is named in
//! `compiler/corpus/README.md` and the number itself is a fact here: at the bound
//! the crate compiles, one file deeper it is refused under `BUSTY002`. A bound that
//! drifts without this test failing is a bound nobody chose.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustyc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustyc"))
}

/// A crate whose `main.rs` declares `mod m0;`, `m0.rs` declares `mod m1;`, … for
/// `files` files in total. The last file declares nothing.
fn chain(name: &str, files: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustyc-module-depth-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("main.rs"), "mod m0;\n\nfn main() {\n    m0::leaf();\n}\n")
        .expect("the root file");
    // A module file looks in a directory named after its stem, so each level is one
    // directory deeper: `m0.rs` declares `mod m1;` and finds `m0/m1.rs`.
    let mut at = dir.clone();
    for level in 1..files {
        let last = level + 1 == files;
        let body = if last {
            "pub fn leaf() {}\n".to_owned()
        } else {
            format!("mod m{level};\n\npub fn leaf() {{\n    m{level}::leaf();\n}}\n")
        };
        std::fs::write(at.join(format!("m{}.rs", level - 1)), body).expect("a file in the chain");
        at = at.join(format!("m{}", level - 1));
        std::fs::create_dir_all(&at).expect("a module directory");
    }
    dir
}

fn compile(source: &Path, out: &Path) -> (Option<i32>, String) {
    let output = Command::new(bustyc())
        .args(["--crate-name", "chain", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(out)
        .arg(source)
        .output()
        .expect("bustyc runs");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn a_chain_at_the_bound_builds_and_one_file_deeper_is_refused() {
    let out = std::env::temp_dir().join(format!("bustyc-module-depth-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).expect("an output directory");

    // The bound counts `mod` files below the root: the root plus 64 of them is a
    // 65-file crate, and it builds.
    let at_bound = chain("at", 65);
    let (code, stderr) = compile(&at_bound.join("main.rs"), &out);
    assert_eq!(code, Some(0), "a 65-file crate must build:\n{stderr}");

    let over = chain("over", 66);
    let (code, stderr) = compile(&over.join("main.rs"), &out);
    assert_eq!(code, Some(1), "a 66-file crate must be refused:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal must be coded:\n{stderr}");
    assert!(stderr.contains("more than 64 module files"), "the refusal must name the bound:\n{stderr}");

    let _ = std::fs::remove_dir_all(&at_bound);
    let _ = std::fs::remove_dir_all(&over);
    let _ = std::fs::remove_dir_all(&out);
}
