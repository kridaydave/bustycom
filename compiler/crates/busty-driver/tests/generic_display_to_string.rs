//! A generic function calling `to_string` on a `Display` parameter has one
//! applicable method per candidate list. A duplicated candidate must not be read
//! as two impls and withhold the body a dependent needs.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_display_parameter_to_string_body_is_carried() {
    let dir = std::env::temp_dir().join(format!("bustc-display-to-string-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(
        dir.join("dep.rs"),
        r#"use core::fmt::Display;
pub fn stringify<T: Display>(message: T) -> String {
    message.to_string()
}
"#,
    )
    .expect("the dependency is written out");
    let dep = Command::new(bustc())
        .args(["--crate-name", "dep", "--edition=2024", "--crate-type", "lib", "--emit=metadata,link", "--out-dir"])
        .arg(&dir)
        .arg(dir.join("dep.rs"))
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&dep.stderr);
    assert!(dep.status.success(), "the dependency compiles:\n{stderr}");
    assert!(!stderr.contains("side body file carries no body"), "the body crosses:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
