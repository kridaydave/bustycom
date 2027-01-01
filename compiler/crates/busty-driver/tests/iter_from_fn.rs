//! `core::iter::from_fn` builds a chain from a closure that returns `Some` until
//! it answers `None`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn from_fn_collects_the_closure_values_until_none() {
    let dir = std::env::temp_dir().join(format!("bustc-iter-from-fn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let mut n = 0u32;
    let v: Vec<u32> = std::iter::from_fn(|| {
        n += 1;
        if n <= 3 {
            Some(n)
        } else {
            None
        }
    })
    .collect();
    println!("{} {} {}", v.len(), v[0], v[2]);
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
        "the from_fn chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3 1 3\n");
}
