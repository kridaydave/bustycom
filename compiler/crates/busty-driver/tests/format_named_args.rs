//! Named `format!` arguments (`format!("{note}", note = value)`) bind by name
//! instead of taking a positional slot; the shape clap_derive's `abort!` uses.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn named_format_arguments_bind_their_placeholder() {
    let dir = std::env::temp_dir().join(format!("bustc-format-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
macro_rules! show {
    ($($format:tt)+) => {{
        let msg = format!($($format)+);
        msg
    }};
}

fn main() {
    let msg = show!("{note}", note = "hi");
    println!("{}", msg);
    println!("{a} {b}", a = 1, b = 2);
    println!("{b} {a}", a = 3, b = 4);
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
        "named format arguments compile; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi\n1 2\n4 3\n");
}
