//! A crate with more than 4096 macro expansions is ordinary macro-heavy code
//! (clap_derive's `quote!` reaches it), not a runaway program.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn more_than_four_thousand_macro_expansions_compile() {
    let dir = std::env::temp_dir().join(format!("bustc-macro-budget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    let mut source = String::from("macro_rules! noop {\n    () => {};\n}\nfn main() {\n");
    for _ in 0..4200 {
        source.push_str("    noop!();\n");
    }
    source.push_str("    println!(\"ok\");\n}\n");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        compiled.status.success(),
        "more than 4096 expansions compile; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n");
}
