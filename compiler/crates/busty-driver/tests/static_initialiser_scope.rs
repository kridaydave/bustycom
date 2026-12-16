//! A constant's initialiser names what the block around it declares.
//!
//! The constant folder resolved a name with the module's path table only, so a
//! `static` a body declares could not be initialised with a name that body's block
//! wrote — `memchr`'s `static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn)` sits
//! inside a macro arm and names the arm's own `fn detect`. The folder now carries the
//! item whose body holds the initialiser and the block it is written in, so it asks
//! the block's names first and the module's after, which is the rule every other
//! resolver here already follows.
//!
//! The second test is the direction that keeps it honest: a block's `fn` is not a
//! name the next function's initialiser has.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-static-scope-{}-{name}", std::process::id()));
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

/// A `static` a body declares takes its initialiser's name from that body's block,
/// and the address it places is callable through the type it declares.
#[test]
fn a_constant_initialiser_names_what_its_block_declares() {
    let (stdout, stderr) = run(
        "fn-in-block",
        r#"
fn main() {
    fn helper() -> u32 { 5 }
    static F: fn() -> u32 = helper;
    println!("{}", F());
}
"#,
    );
    assert_eq!(stdout, "5\n", "the block's own `fn` initialises the static:\n{stderr}");
}

/// The same through a macro arm, which is memchr's shape: the `static` and the `fn`
/// it names are both written by the transcriber, so neither exists before expansion.
#[test]
fn a_constant_an_arm_writes_names_the_arms_own_function() {
    let (stdout, stderr) = run(
        "arm",
        r#"
macro_rules! slot {
    () => {{
        fn helper() -> u32 { 7 }
        static F: fn() -> u32 = helper;
        println!("{}", F());
    }};
}

fn main() {
    slot!();
}
"#,
    );
    assert_eq!(stdout, "7\n", "an arm's `fn` initialises an arm's `static`:\n{stderr}");
}

/// And a block's `fn` is that block's: the next function's initialiser cannot name
/// it, which is what stops this becoming "every block's items are everywhere".
#[test]
fn a_blocks_function_is_not_the_next_functions() {
    let (_stdout, stderr) = run(
        "scoped",
        r#"
fn first() -> u32 {
    fn helper() -> u32 { 5 }
    static F: fn() -> u32 = helper;
    F()
}

static G: fn() -> u32 = helper;

fn main() {
    println!("{}", first());
}
"#,
    );
    assert!(
        stderr.contains("helper"),
        "a block's `fn` is not a name the module has:\n{stderr}"
    );
}


/// A function's address cast to a raw pointer inside a folded initialiser is the
/// symbol it already is, and the emitter places it in a raw pointer slot exactly as
/// it places one in a `fn` pointer slot. This is `memchr`'s dispatch verbatim:
/// `static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn)`, where `Fn = *mut ()`,
/// and both the fold and the placement refused it before this unit.
#[test]
fn a_function_address_survives_a_cast_in_a_folded_initialiser() {
    let (stdout, stderr) = run(
        "atomic-fn-addr",
        r#"
use std::sync::atomic::{AtomicPtr, Ordering};

type Fn = *mut ();

fn detect(_x: u8) -> u8 { 0 }

static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn);

fn main() {
    println!("{}", FN.load(Ordering::Relaxed).is_null());
}
"#,
    );
    assert_eq!(stdout, "false\n", "the address is placed and read back non-null:\n{stderr}");
}
=======
