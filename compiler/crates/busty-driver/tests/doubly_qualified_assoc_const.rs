//! `<T as A>::B::C` — an associated constant behind a qualified path whose self
//! type is itself a qualified associated type.
//!
//! memchr writes `<<V as Vector>::Eq as CmpEq>::Mask::first_offset` at
//! `src/arch/generic/memchr.rs:154` and this build refused the whole path at the
//! parser on both front ends, so neither the type nor the item behind it was
//! read. The corpus sees the value (`conformance/corpus/items/
//! assoc_const_doubly_qualified_path.rs`); this test reads it, and reads the two
//! boundaries beside it: a second type in the tail is rustc's `E0223` rather than
//! a longer walk, and an associated *function* used as a value is refused by
//! naming the construct rather than as a name the type does not have.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-doubly-qualified-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(dir: &Path, name: &str, source: &str) -> std::process::Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")))
        .output()
        .expect("this compiler runs")
}

/// `<<T as A>::B as C>::D::N` at a struct, a generic instantiation and a
/// primitive behind the same tail.
const PASSES: &str = r#"
trait MoveMask: Copy {
    const FIRST_OFFSET: usize;
}

trait CmpEq: Copy {
    type Mask: MoveMask;
}

trait Vector {
    type Eq: CmpEq;
}

#[derive(Clone, Copy)]
struct Wide;
#[derive(Clone, Copy)]
struct WideEq;
#[derive(Clone, Copy)]
struct WideMask(u32);

impl Vector for Wide {
    type Eq = WideEq;
}

impl CmpEq for WideEq {
    type Mask = WideMask;
}

impl MoveMask for WideMask {
    const FIRST_OFFSET: usize = 3;
}

#[derive(Clone, Copy)]
struct Narrow;
#[derive(Clone, Copy)]
struct NarrowEq;

impl Vector for Narrow {
    type Eq = NarrowEq;
}

impl CmpEq for NarrowEq {
    type Mask = u8;
}

impl MoveMask for u8 {
    const FIRST_OFFSET: usize = 9;
}

fn offset<V: Vector>() -> usize {
    <<V as Vector>::Eq as CmpEq>::Mask::FIRST_OFFSET
}

fn main() {
    let direct = <<Wide as Vector>::Eq as CmpEq>::Mask::FIRST_OFFSET;
    println!("{}", direct);
    println!("{}", offset::<Wide>() * 8);
    println!("{}", offset::<Narrow>());
}
"#;

#[test]
fn the_constant_behind_a_doubly_qualified_path_reads_its_value() {
    let dir = scratch("passes");
    let built = build(&dir, "passes.rs", PASSES);
    assert!(built.status.success(), "the path resolves: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("passes.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "3\n24\n9\n",
        "every read is the value the impl gave it: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

fn refused(name: &str, source: &str) -> String {
    let dir = scratch(name);
    let built = build(&dir, &format!("{name}.rs"), source);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "the shape is refused: {stderr}");
    stderr
}

#[test]
fn a_second_type_in_the_tail_is_rustc_s_e0223() {
    let stderr = refused(
        "two-types",
        r#"
trait A { type B; }
trait C { type D; }
struct S;
struct B1;
struct D1;
impl A for S { type B = B1; }
impl C for B1 { type D = D1; }
fn main() {
    let n = <S as A>::B::D::MAX;
    println!("{}", n);
}
"#,
    );
    assert!(stderr.contains("error[E0223]"), "the code is rustc's own: {stderr}");
    assert!(
        stderr.contains("`D` names a type") && stderr.contains("the trait that declares it is the qualifier"),
        "the refusal names the hop and what a path through it needs: {stderr}"
    );
}

/// The item behind the path is a *function*, and this build now takes its
/// address: `Mask::first_offset` is a method of the associated type the path
/// settles to, so the item is a `fn(Mask) -> usize` and calling it prints what
/// the impl returns. Before that, the whole shape was refused as "an associated
/// function read as a value" — the wall `#1210` was allowed to leave standing.
#[test]
fn an_associated_function_used_as_a_value_is_its_address() {
    let dir = scratch("function");
    let built = build(&dir, "function.rs", r#"
trait MoveMask: Copy { fn first_offset(self) -> usize; }
trait CmpEq: Copy { type Mask: MoveMask; }
trait Vector { type Eq: CmpEq; }
#[derive(Clone, Copy)]
struct Wide;
#[derive(Clone, Copy)]
struct WideEq;
#[derive(Clone, Copy)]
struct WideMask;
impl Vector for Wide { type Eq = WideEq; }
impl CmpEq for WideEq { type Mask = WideMask; }
impl MoveMask for WideMask { fn first_offset(self) -> usize { 5 } }
fn main() {
    let f = <<Wide as Vector>::Eq as CmpEq>::Mask::first_offset;
    println!("{}", f(WideMask));
}
"#);
    assert!(built.status.success(), "the method's address is a value: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("function.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "5\n",
        "the item calls the impl's own body: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
