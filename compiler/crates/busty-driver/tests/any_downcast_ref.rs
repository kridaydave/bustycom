//! `dyn Any::downcast_ref` checks the runtime type and returns the matching reference.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn any_downcast_ref_matches_the_runtime_type() {
    let dir = std::env::temp_dir().join(format!("bustc-any-downcast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(
        &file,
        r#"
use std::any::Any;
use std::sync::Arc;
struct V(u32);
fn main() {
    let a: Arc<dyn Any + Send + Sync> = Arc::new(V(3));
    let r = a.downcast_ref::<V>();
    println!("{}", r.map(|v| v.0).unwrap_or(0));
    let z = a.downcast_ref::<u32>();
    println!("{}", z.is_some());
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
        "downcast_ref compiles; stderr: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\nfalse\n");
}
