//! `Option<&T>::into_iter()` yields the payload reference as a one-item chain,
//! including over an `Option<&T>` produced by `Option::as_ref`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn option_ref_into_iter_walks_the_reference_payload() {
    let dir = std::env::temp_dir().join(format!("bustc-optref-into-iter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let n = 5u32;
    let x: Option<&u32> = Some(&n);
    let v: Vec<&u32> = x.into_iter().collect();
    println!("{} {}", v.len(), *v[0]);

    let holder = Some(9u32);
    let more: Vec<&u32> = holder.as_ref().into_iter().collect();
    println!("{} {}", more.len(), *more[0]);

    let y: Option<&u32> = None;
    println!("{}", y.into_iter().count());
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
        "Option<&T>::into_iter compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 5\n1 9\n0\n");
}
