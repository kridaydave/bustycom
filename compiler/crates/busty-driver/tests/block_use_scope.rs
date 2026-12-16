//! A block's `use` is a name the block's own items see.
//!
//! rustc gives a block's imports the block's scope, so an item the same block declares
//! resolves them — in its signature and in its body. This build kept them nowhere item
//! registration could see: a block `use` is a statement, not an item, so it never
//! reached the pass that binds names, and the checker's per-body table is why an
//! *expression* in that block resolved the name and an item beside it did not.
//! `memchr` writes its `use core::sync::atomic::{AtomicPtr, Ordering};` inside
//! `unsafe_ifunc!`'s arm, beside the `static FN` whose type names it.
//!
//! The last test is the direction that keeps this honest: a block's import is not the
//! module's, so a neighbouring function must still refuse.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-block-use-{}-{name}", std::process::id()));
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

/// The two type lookups that had no block scope: a bare name, and a generic type
/// applied to arguments (which reads a different arm of the type resolver).
#[test]
fn a_type_the_block_imported_is_in_an_items_signature() {
    let (stdout, stderr) = run(
        "signatures",
        r#"
fn plain_name() -> u32 {
    use std::num::NonZeroU32;
    fn take(n: NonZeroU32) -> u32 { n.get() }
    take(NonZeroU32::new(3).unwrap())
}

fn applied() -> u32 {
    use std::cell::RefCell;
    fn filled(c: RefCell<u32>) -> u32 { *c.borrow() }
    filled(RefCell::new(5))
}

fn main() {
    println!("{}", plain_name());
    println!("{}", applied());
}
"#,
    );
    assert_eq!(stdout, "3\n5\n", "a block's import reaches an item's signature:\n{stderr}");
}

/// And the item's *body*, which is the third lookup: the name inside `helper`'s body
/// resolves in the block that wrote the `use`.
#[test]
fn a_type_the_block_imported_is_in_an_items_body() {
    let (stdout, stderr) = run(
        "bodies",
        r#"
fn main() {
    use std::num::NonZeroU32;
    fn helper() -> u32 { NonZeroU32::new(9).unwrap().get() }
    println!("{}", helper());
}
"#,
    );
    assert_eq!(stdout, "9\n", "a block's import reaches an item's body:\n{stderr}");
}

/// An `impl` block's methods are items the block declares, so the same import
/// reaches a method's signature and its body — and the `impl` may be one a macro
/// arm hoisted into the block, which is the shape the wall was found in.
#[test]
fn an_impl_method_sees_the_block_that_declared_its_impl() {
    let (stdout, stderr) = run(
        "method",
        r#"
mod lib {
    pub mod mynet { pub struct Addrish(pub u8); }
    pub fn bump(n: u8) -> u8 { n + 1 }
}
trait Visitor { type Value; fn value() -> Self::Value; }
macro_rules! decl { () => {
    struct EnumVisitor;
    impl Visitor for EnumVisitor {
        type Value = Addrish;
        fn value() -> Addrish { Addrish(bump(2)) }
    }
}; }
fn run() -> u8 {
    { use crate::lib::mynet::Addrish; use crate::lib::bump; decl!(); EnumVisitor::value().0 }
}
fn main() { println!("{}", run()); }
"#,
    );
    assert_eq!(stdout, "3\n", "a block's import reaches an impl's method:\n{stderr}");
}

/// The direction that stops this becoming "every block's import is everywhere": a
/// `use` written in one function's block is not a name the next function has, and
/// rustc refuses the program.
#[test]
fn a_blocks_import_is_not_the_next_functions_name() {
    let (_stdout, stderr) = run(
        "scoped",
        r#"
fn first() -> u32 {
    use std::num::NonZeroU32;
    NonZeroU32::new(1).unwrap().get()
}

fn second() -> u32 {
    NonZeroU32::new(2).unwrap().get()
}

fn main() {
    println!("{} {}", first(), second());
}
"#,
    );
    assert!(
        stderr.contains("NonZeroU32") && (stderr.contains("E0433") || stderr.contains("E0425")),
        "a block's import is that block's alone:\n{stderr}"
    );
}
