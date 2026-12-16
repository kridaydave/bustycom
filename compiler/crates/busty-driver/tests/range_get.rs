//! `s.get(a..b)` answers the subslice or nothing.
//!
//! `memchr`'s portable `memmem` asks for the checked range form and could not compile
//! while it was refused by name. The shape is the one `strip_prefix` already composes —
//! a guard, a `SliceRange` and `None` past it — with the range's own bounds as the
//! guard, so the row that matters is the one rustc answers `None` to: a range that runs
//! past the end must not clamp.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-range-get-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let binary = out.join("probe");
    let stdout = match binary.exists() {
        true => {
            let ran = Command::new(&binary).output().expect("the program runs");
            String::from_utf8_lossy(&ran.stdout).into_owned()
        }
        false => String::new(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    (stdout, stderr)
}

/// Every spelled form, and the out-of-range row that must answer `None` rather than a
/// clamped subslice.
#[test]
fn a_checked_range_answers_the_subslice_or_nothing() {
    let (stdout, stderr) = run(
        "spellings",
        r#"
fn main() {
    let s = [10u8, 20, 30, 40];
    println!("{:?}", s.get(1..3));
    println!("{:?}", s.get(1..));
    println!("{:?}", s.get(..2));
    println!("{:?}", s.get(3..9));
    println!("{:?}", s.get(1..3).map(|x| x.len()));
}
"#,
    );
    let expected = "Some([20, 30])\nSome([20, 30, 40])\nSome([10, 20])\nNone\nSome(2)\n";
    assert_eq!(stdout, expected, "every row is rustc's:\n{stderr}");
}

/// And the guard reads the range's end, not a clamped one: `2..=6` is past the end of a
/// four-element array, so it is `None` — `..=3` is the whole thing and is not.
#[test]
fn an_inclusive_range_past_the_end_is_none() {
    let (stdout, stderr) = run(
        "inclusive",
        r#"
fn main() {
    let s = [10u8, 20, 30, 40];
    println!("{:?}", s.get(0..=3));
    println!("{:?}", s.get(2..=6));
}
"#,
    );
    assert_eq!(stdout, "Some([10, 20, 30, 40])\nNone\n", "the inclusive end is one past:\n{stderr}");
}
