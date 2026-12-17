//! `V::Mask::item` — an item of an associated type, reached through the *shorthand*
//! spelling of the projection.
//!
//! `doubly_qualified_assoc_const.rs` covers `<<V as Vector>::Eq as CmpEq>::Mask::N`,
//! which memchr 2.8.4 writes. memchr 2.8.3 writes `V::Mask::first_offset` at
//! `src/arch/generic/memchr.rs:154`, and that path was resolved as an item in a
//! module named `V`: the qualifier `V::Mask` names a *type*, so it has no def and
//! the module walk answered "could not find `V`" for a program rustc accepts.
//!
//! The value is the same one the qualified spelling reads, so both spellings print
//! the same bytes; the boundary beside it is a hop no trait binds, which is rustc's
//! `E0220` at the hop rather than a missing module.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-assoc-shorthand-{}-{name}", std::process::id()));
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

/// The shape memchr writes: a mask's method read as a value out of `V::Mask`, passed
/// to a parameter bounded by `impl Fn(V::Mask) -> usize`, and the mask's own
/// associated constant behind the same shorthand.
const PASSES: &str = r#"
trait MoveMask: Copy {
    const LIMIT: usize;
    fn first_offset(self) -> usize;
}

trait Vector: Copy {
    type Mask: MoveMask;
    fn movemask(self) -> Self::Mask;
}

#[derive(Clone, Copy)]
struct Mask16(u32);

#[derive(Clone, Copy)]
struct Wide(u8);

impl MoveMask for Mask16 {
    const LIMIT: usize = 32;
    fn first_offset(self) -> usize {
        self.0 as usize
    }
}

impl Vector for Wide {
    type Mask = Mask16;
    fn movemask(self) -> Mask16 {
        Mask16(self.0 as u32)
    }
}

struct One<V> {
    v1: V,
}

impl<V: Vector> One<V> {
    fn find(&self) -> usize {
        let topos = V::Mask::first_offset;
        self.chunk(self.v1, topos)
    }

    fn limit(&self) -> usize {
        V::Mask::LIMIT
    }

    fn chunk(&self, v: V, mask_to_offset: impl Fn(V::Mask) -> usize) -> usize {
        mask_to_offset(v.movemask())
    }
}

fn main() {
    let one = One { v1: Wide(7) };
    println!("{}", one.find());
    println!("{}", one.limit());
}
"#;

#[test]
fn an_item_behind_a_shorthand_projection_is_read() {
    let dir = scratch("passes");
    let built = build(&dir, "passes.rs", PASSES);
    assert!(built.status.success(), "the shorthand path resolves: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("passes.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "7\n32\n",
        "the method and the constant are the impl's own: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

#[test]
fn a_hop_no_trait_binds_is_rustc_s_e0220() {
    let dir = scratch("missing-hop");
    let built = build(
        &dir,
        "missing.rs",
        r#"
trait Vector: Copy {
    type Mask;
}
impl Vector for u8 {
    type Mask = u8;
}
fn first<V: Vector>(_v: V) -> u8 {
    let mask = V::Nope::MAX;
    mask
}
fn main() {
    println!("{}", first(1u8));
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "the shape is refused: {stderr}");
    assert!(stderr.contains("error[E0220]"), "the code is rustc's own: {stderr}");
    assert!(stderr.contains("associated type `Nope`"), "the refusal names the hop: {stderr}");
}
