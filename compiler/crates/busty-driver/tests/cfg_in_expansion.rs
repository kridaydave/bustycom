//! A `#[cfg]` an arm writes is judged by the crate's cfg set.
//!
//! rustc evaluates `#[cfg]` after expansion and does not care where the attribute
//! came from, so a transcriber's `#[cfg(feature = "logging")] { … }` is dead when
//! the feature is off. This build parsed an arm's output with no cfg set at all,
//! which kept every gated statement an arm wrote — and `memchr` writes its logging
//! shim exactly that way, `debug!` → `log!` → a gated block around `log::debug!`,
//! so the dead block was walked and `log::debug!` refused by name.
//!
//! Two splices carry it: the statement walk (a `log!(…)` written as a statement)
//! and the tail of a statement-position expansion (`debug!(…)` whose arm's body is
//! `log!(…)` with no braces), which is a macro call in the statement slot it was
//! written in. The `live!` arm is the direction that keeps this honest: a `#[cfg]`
//! that holds is still a block this build compiles.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-cfg-in-expansion-{}-{name}", std::process::id()));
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

/// A gated block an arm writes, in statement position: the dead one is not checked
/// and the live one is, so the arm answers one block or the other.
#[test]
fn a_gated_statement_an_arm_writes_is_judged_by_the_crates_cfg_set() {
    let (stdout, stderr) = run(
        "statement",
        r#"
macro_rules! log {
    ($($tt:tt)*) => {
        #[cfg(feature = "logging")]
        {
            $($tt)*
        }
    }
}

macro_rules! live {
    ($($tt:tt)*) => {
        #[cfg(not(feature = "logging"))]
        {
            $($tt)*
        }
    }
}

fn main() {
    // `u8` from a `&str` is a type error if this block is ever checked.
    log!(let dead: u8 = "not a number";);
    live!(println!("kept"));
    println!("ok");
}
"#,
    );
    assert_eq!(stdout, "kept\nok\n", "the dead block is dropped and the live one kept:\n{stderr}");
}

/// The tail of a statement-position expansion is a macro call in the statement slot
/// it was written in: `debug!` writes `log!(log::debug!(…))` with no braces, and the
/// gated block is what the inner call writes.
#[test]
fn a_macro_call_in_the_tail_of_an_arm_is_spliced_as_statements() {
    let (stdout, stderr) = run(
        "tail",
        r#"
macro_rules! log {
    ($($tt:tt)*) => {
        #[cfg(feature = "logging")]
        {
            $($tt)*
        }
    }
}

macro_rules! debug {
    ($($tt:tt)*) => { log!(log::debug!($($tt)*)) }
}

fn main() {
    debug!("this format argument is never expanded");
    println!("ok");
}
"#,
    );
    assert_eq!(stdout, "ok\n", "the dead block is dropped before `log::debug!` is expanded:\n{stderr}");
}

/// And an arm whose tail is a macro call still produces the block's value, so the
/// splice cannot quietly stop answering with one.
#[test]
fn a_tail_macro_call_still_answers_the_blocks_value() {
    let (stdout, stderr) = run(
        "value",
        r#"
macro_rules! plainly {
    ($x:expr) => { $x };
}

fn main() {
    let n: u8 = plainly!(4u8 + 3);
    println!("{}", n);
}
"#,
    );
    assert_eq!(stdout, "7\n", "the spliced tail is the block's value:\n{stderr}");
}
