//! `trim_start_matches` on a receiver the statement built: the view it answers
//! outlives the synthesized block's `let`, and the temporary `String` behind it
//! must live until the enclosing statement ends.
//!
//! `s.to_string().trim_start_matches("r#").len()` answered 4 — the untrimmed
//! length — because the temporary was released at the end of the block's own
//! `let` statement and the outer `.len()` read the freed bytes; wrapping the
//! same view in `String::from` printed garbage.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_temporary_receiver_survives_until_the_statement_ends() {
    let dir = std::env::temp_dir().join(format!("bustc-trim-temporary-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("trim_temporary.rs");
    std::fs::write(
        &source,
        r#"fn main() {
    let s = String::from("r#id");
    println!("{}", s.to_string().trim_start_matches("r#").len());
    let t = s.to_string();
    println!("{}", t.trim_start_matches("r#").len());
    println!("{}", String::from("r#id").trim_start_matches("r#").len());
    println!("{}", String::from(s.to_string().trim_start_matches("r#")));
    println!("{}", s.to_string().trim_start_matches("r#"));
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("trim_temporary");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused the temporary receiver:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "2\n2\n2\nid\nid\n",
        "stderr: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
