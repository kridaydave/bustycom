//! `collect::<Result<Vec<T>, E>>()` over a chain of `Result` items short-circuits
//! on the first `Err` and otherwise answers the vector, so `?` applies to it.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn collect_result_short_circuits_on_the_first_error() {
    let dir = std::env::temp_dir().join(format!("bustc-collect-result-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn collect(fail: bool) -> Result<Vec<u32>, String> {
    let v: Vec<u32> = (0..4u32)
        .map(|x| {
            if fail && x == 1 {
                Err("first".to_string())
            } else if fail && x == 3 {
                Err("second".to_string())
            } else {
                Ok(x)
            }
        })
        .collect::<Result<Vec<u32>, String>>()?;
    Ok(v)
}

fn main() {
    match collect(false) {
        Ok(v) => println!("{} {} {} {}", v.len(), v[0], v[1], v[3]),
        Err(e) => println!("err {}", e),
    }
    match collect(true) {
        Ok(v) => println!("ok {}", v.len()),
        Err(e) => println!("err {}", e),
    }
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
        "the Result-collecting chain compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "4 0 1 3\nerr first\n");
}
