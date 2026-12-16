//! An item an arm writes is an item of the block the arm expanded to.
//!
//! rustc gives a block's items the block's scope, and a macro invocation in
//! statement position is a block: `m!()` whose arm writes `static FN` declares `FN`
//! for the code beside it in that arm, and for nothing else. This build hoisted the
//! items a body *wrote* before expanding it, so every item an arm wrote was either
//! invisible (`E0425 cannot find value`) or, once hoisted into the function, visible
//! to the whole body — which is a worse answer than the refusal, because rustc
//! refuses the second program.
//!
//! The corpus holds both halves (`items/item_in_macro_block.rs` and
//! `errors/item_from_another_expansion.rs`); these tests hold the diagnostics and
//! the shapes a corpus row cannot: a body's expansion is `E0425` at the use, and a
//! name an *eager* body's expansion declared — the body of a function a macro wrote
//! — is hoisted the same way.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-macro-block-item-{}-{name}", std::process::id()));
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

/// The item, the transcriber's initialiser, and the `impl` whose header names a
/// type the same arm declared: each printed, in the arm, with the value rustc
/// prints.
#[test]
fn an_item_an_arm_writes_is_in_scope_in_that_arm() {
    let (stdout, stderr) = run(
        "visible",
        r#"
macro_rules! plain {
    () => {{ static FN: u8 = 3; println!("{}", FN); }};
}

macro_rules! from_transcriber {
    ($x:expr) => {{ static FN: u8 = $x; println!("{}", FN); }};
}

macro_rules! declares_a_type {
    () => {{
        struct Point { n: u8 }
        impl Point { fn get(&self) -> u8 { self.n } }
        let p: Point = Point { n: 7 };
        println!("{}", p.get());
    }};
}

fn main() {
    plain!();
    from_transcriber!(9);
    declares_a_type!();
}
"#,
    );
    assert_eq!(stdout, "3\n9\n7\n", "each arm reads its own item:\n{stderr}");
}

/// The other direction: two arms in one body are two blocks, and the name one
/// declared is not the other's. A fix that hoisted both into the function would
/// compile this program, and rustc does not.
#[test]
fn a_name_from_another_expansions_block_is_not_found() {
    let (_stdout, stderr) = run(
        "scoped",
        r#"
macro_rules! declares {
    () => {{ static FN: u8 = 3; }};
}

macro_rules! reads {
    () => {{ println!("{}", FN); }};
}

fn main() {
    declares!();
    reads!();
}
"#,
    );
    assert!(
        stderr.contains("E0425") && stderr.contains("cannot find value `FN` in this scope"),
        "an item of another arm's block is not a name this one can see:\n{stderr}"
    );
}

/// A block's names reach the items the block declares: the `fn` an arm writes
/// reads the `static` the same arm wrote, which is the block's scope arriving at
/// the function's own body rather than only at the statements beside it.
#[test]
fn a_functions_body_sees_the_names_its_block_declared() {
    let (stdout, stderr) = run(
        "siblings",
        r#"
macro_rules! both {
    () => {{
        static A: u8 = 5;
        fn helper() -> u8 { A }
        println!("{}", helper());
    }};
}

fn main() {
    both!();
}
"#,
    );
    assert_eq!(stdout, "5\n", "the block's items are the block's, body included:\n{stderr}");
}

/// The module a body was written in is the module its expansion's items belong to:
/// hoisting them to the crate root left the body that declared them unable to name
/// them, because a body resolves in its own module's namespaces.
#[test]
fn an_arms_items_belong_to_the_module_the_body_was_written_in() {
    let (stdout, stderr) = run(
        "module",
        r#"
macro_rules! plain {
    () => {{ static FN: u8 = 3; println!("{}", FN); }};
}

mod inner {
    pub fn plain_here() {
        plain!();
    }
}

mod outer {
    pub mod deeper {
        pub fn plain_here() {
            plain!();
        }
    }
}

fn main() {
    inner::plain_here();
    outer::deeper::plain_here();
}
"#,
    );
    assert_eq!(stdout, "3\n3\n", "an arm's items are the module's, at any depth:\n{stderr}");
}

/// And they are that module's alone: a name a module's arm declared is not one the
/// crate root's body can see, which is the direction that stops the fix from
/// becoming "every module's expansion is visible everywhere".
#[test]
fn a_name_a_modules_arm_declared_is_not_the_crate_roots() {
    let (_stdout, stderr) = run(
        "module-scoped",
        r#"
macro_rules! declares {
    () => {{ static hidden: u8 = 3; }};
}

macro_rules! reads {
    () => {{ println!("{}", hidden); }};
}

mod inner {
    pub fn declare_here() {
        declares!();
    }
}

fn main() {
    inner::declare_here();
    reads!();
}
"#,
    );
    assert!(
        stderr.contains("E0425") && stderr.contains("cannot find value `hidden` in this scope"),
        "a module's arm declares the module's name, not the crate's:\n{stderr}"
    );
}
