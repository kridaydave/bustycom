//! A `static` whose initialiser reads a table through a pointer, and then reads a
//! *field* of what it read.
//!
//! `*TABLE.as_ptr().add(k)` is one element of an array constant: the address is the
//! array's own and the offset is a constant, so the evaluation reads the element
//! instead of modelling an address. What it placed only for a `let` binding was the
//! element's *field list* — `let h = unsafe { *TABLE.as_ptr().add(k) }; h.hi` folded
//! while `unsafe { *TABLE.as_ptr().add(k) }.hi` was refused as `the field hi, which
//! this evaluation cannot place`. `zmij`'s significance table is a `[uint128; 23]`
//! read by offset and then by field, so a table generator written without the
//! intermediate binding was a wall in the same family.
//!
//! The field list now comes from the base expression's declared shape when no
//! binding holds it — the same rule `let` uses — so the two spellings agree. Every
//! program prints what rustc prints, byte for byte; the last two are the boundaries
//! this must not widen, and they are refused rather than folded.
//!
//! Compile a case under `~/.capy/work/tmp` if it needs a corpus copy: a per-item
//! object goes to the temp directory now, but a compiler old enough to write
//! `busty_out.objN/` beside the source would dirty the corpus.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-static-ptr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, &format!("{name}-rustc"));
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// `(exit code, stderr)` for a program expected to be refused before it runs.
fn refuse(source: &str, name: &str) -> (Option<i32>, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// A table of structs read by offset and then by field, at the item and inside the
/// `const fn` a second `static` calls: the two spellings of one mechanism, and the
/// scalar form beside them.
#[test]
fn a_static_reads_a_field_of_what_the_pointer_returned() {
    let out = same_as_rustc(
        r#"
#[derive(Clone, Copy)]
struct Pair {
    hi: u64,
    lo: u64,
}

const TABLE: [Pair; 3] = [
    Pair { hi: 0xaf8e5410288e1b6f, lo: 0x07ecf0ae5ee44dda },
    Pair { hi: 0xb1442798f49ffb4a, lo: 0x99cd11cfdf41779d },
    Pair { hi: 0xb2fe3f0b8599ef07, lo: 0x861fa7e6dcb4aa15 },
];

const SEEDS: [u32; 4] = [11, 22, 33, 44];

const fn fold() -> u64 {
    let mut i = 0;
    let mut acc = 0u64;
    while i < 3 {
        let hi = unsafe { *TABLE.as_ptr().add(i) }.hi;
        let lo = unsafe { *TABLE.as_ptr().add(i) }.lo;
        acc = acc.wrapping_add(hi ^ lo);
        i += 1;
    }
    acc
}

static PICKED: u64 = unsafe { *TABLE.as_ptr().add(1) }.hi;
static SEEDED: u32 = unsafe { *SEEDS.as_ptr().add(2) } * 3;
static FOLDED: u64 = fold();

fn main() {
    println!("{:x} {} {}", PICKED, SEEDED, FOLDED);
}
"#,
        "field-of-element",
    );
    assert_eq!(out, "b1442798f49ffb4a 99 418117896572905630\n");
}

/// The boundary: a field list is only what the *element type* declares. A pointer
/// into a table of numbers has no field to place, so the field read is refused by
/// name rather than answered from the first word of the array.
#[test]
fn a_field_of_a_number_read_through_a_pointer_still_refuses() {
    let (code, stderr) = refuse(
        r#"
const NUMS: [u64; 2] = [7, 8];

static X: u64 = unsafe { *NUMS.as_ptr().add(0) }.absent;

fn main() {
    println!("{}", X);
}
"#,
        "number-field",
    );
    assert_ne!(code, Some(0), "a field of a `u64` was accepted:\n{stderr}");
    assert!(
        stderr.contains("the field `absent`, which this evaluation cannot place"),
        "and the refusal names the field it could not place:\n{stderr}"
    );
}

/// The wall this unit did not cross, stated so it stays named: a pointer kept in a
/// binding is an *address* the evaluation would have to model, and `*p` after it is
/// refused rather than folded from the first array the name happened to hold.
#[test]
fn a_pointer_in_a_binding_is_refused_by_name() {
    let (code, stderr) = refuse(
        r#"
const TABLE: [u64; 4] = [10, 20, 30, 40];

const fn at(i: usize) -> u64 {
    let p = TABLE.as_ptr().add(i);
    unsafe { *p }
}

static X: u64 = at(2);

fn main() {
    println!("{}", X);
}
"#,
        "pointer-binding",
    );
    assert_ne!(code, Some(0), "a pointer in a binding was folded:\n{stderr}");
    assert!(
        stderr.contains("the method `as_ptr`, which this evaluation does not fold over that receiver"),
        "and the refusal names the pointer it met:\n{stderr}"
    );
}
