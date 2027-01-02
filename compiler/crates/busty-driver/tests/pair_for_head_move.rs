//! `for (a, b) in pairs`: each half the head binds by value is a move out of the
//! pair, not a copy.
//!
//! A synthesized `let a = pair.0` read the field without cutting it, so the pair
//! still owned the value the binding also owned, and the turn's drop of the pair
//! freed the buffer the body was still using. The admission shape is a `Vec` of
//! pairs whose elements own a `String`: `for (t, _) in v { println!("{}", t.s); }`.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

#[test]
fn a_pair_head_takes_its_owning_fields_out_of_the_pair() {
    let dir = std::env::temp_dir().join(format!("bustc-pair-for-head-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let source = dir.join("pairs.rs");
    std::fs::write(
        &source,
        r#"struct S { s: String, n: u8 }
fn main() {
    let mut v: Vec<(S, u8)> = Vec::new();
    v.push((S { s: String::from("left"), n: 1 }, 7));
    v.push((S { s: String::from("right"), n: 2 }, 8));
    for (t, k) in v {
        println!("{} {}", t.s, k);
    }
    let mut w: Vec<(String, String)> = Vec::new();
    w.push((String::from("a"), String::from("b")));
    for (first, second) in w {
        println!("{} {}", first, second);
    }
}
"#,
    )
    .expect("the program is written out");
    let binary = dir.join("pairs");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "this build refused the pair head:\n{stderr}");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert!(
        ran.status.success(),
        "the pair head crashed: status {:?}, stderr: {}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "left 7\nright 8\na b\n");
    let _ = std::fs::remove_dir_all(&dir);
}
