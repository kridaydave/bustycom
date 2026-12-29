//! A reference to a closure is callable, as rustc's blanket `Fn` impls promise.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_reference_to_a_closure_can_be_called() {
    let dir = std::env::temp_dir().join(format!("bustc-ref-closure-call-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn apply<F: Fn(u32) -> bool>(f: F, x: u32) -> bool {
    let r = &f;
    r(x)
}
fn main() {
    println!("{}", apply(|x| x > 1, 3));
    let even = |x: &&u32| **x % 2 == 0;
    let values: Vec<u32> = vec![1, 2, 3, 4];
    println!("{}", values.iter().filter(&even).count());
}
"#,
    )
    .expect("the program");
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
        "the referenced closure compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\n2\n");

    let bad = dir.join("bad.rs");
    std::fs::write(
        &bad,
        r#"
fn main() {
    let even = |x: &u32| *x % 2 == 0;
    let values: Vec<u32> = vec![1, 2, 3, 4];
    println!("{}", values.iter().filter(&even).count());
}
"#,
    )
    .expect("the bad program");
    let refused = Command::new(bustc())
        .args(["--crate-name", "probe_bad", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&bad)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "a predicate taking the wrong reference depth is refused; stderr: {stderr}");
    assert!(
        stderr.contains("mismatched types: expected `&&u32`, found `&u32`"),
        "the refusal names the argument mismatch: {stderr}"
    );
}
