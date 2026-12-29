//! A `filter_map` closure with an early `return None` infers its `Option<B>` return.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn filter_map_closure_with_early_return_infers_option_payload() {
    let dir = std::env::temp_dir().join(format!("bustc-filter-map-return-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
fn main() {
    let xs = vec![1u8, 2];
    let out: Vec<(usize, (String, Option<String>))> = xs.iter().filter_map(|s| {
        if *s == 99 { return None; }
        Some((1usize, (s.to_string(), Some(s.to_string()))))
    }).collect();
    println!("{}", out.len());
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
        "the filter_map closure compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
}
