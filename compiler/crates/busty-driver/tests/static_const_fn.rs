//! A `const fn` call in a `static` (or `const`) initialiser.
//!
//! rustc evaluates a `const fn`'s body where the constant is declared. This build
//! built the initialiser where the constant was read — which is the same value only
//! if the call is a constant expression at all — and refused the call outright, so
//! every crate that computes a table in a `const fn` was unbuildable: `zmij`'s
//! `static STATIC_DATA: Data = Data { div100: Data::splat32(DIV100_SIG), … }` was
//! its first wall and its only error.
//!
//! What these tests pin is the value, against rustc's, and not the shape of the
//! fix: each program prints something a zeroed static cannot print, so a static
//! that was defaulted rather than initialised is a failing assertion rather than a
//! silent `0`. The call that is *not* a `const fn` stays refused, because that is
//! what separates a constant from a body.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-static-const-fn-{}-{name}", std::process::id()));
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
    assert!(
        built.status.success(),
        "{} refused the program:\n{stderr}",
        compiler.display()
    );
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

/// A scalar `static` whose initialiser is a `const fn` call: the value read at run
/// time is the one the body computes, in both item kinds and at both widths.
#[test]
fn a_scalar_static_initialised_by_a_const_fn_reads_the_computed_value() {
    let out = same_as_rustc(
        r#"
const fn double(x: u32) -> u32 {
    x * 2
}

const fn square(x: u64) -> u64 {
    x * x
}

static DOUBLED: u32 = double(21);
const SQUARED: u64 = square(3_000_001);

fn main() {
    println!("{}", DOUBLED);
    println!("{}", SQUARED);
}
"#,
        "scalar",
    );
    assert_eq!(out, "42\n9000006000001\n");
}

/// The `zmij` shape: an associated `const fn` reached through the type, which calls
/// another one through `Self`. The value is a shifted splat, so nothing but the
/// evaluated body prints it.
#[test]
fn a_const_fn_that_calls_another_through_self_is_evaluated() {
    let out = same_as_rustc(
        r#"
struct Data;

impl Data {
    const fn splat64(x: u64) -> u128 {
        ((x as u128) << 64) | x as u128
    }

    const fn splat32(x: u32) -> u128 {
        Self::splat64(((x as u64) << 32) | x as u64)
    }
}

const SIG: u32 = 0x51eb_851f;

static SPLAT: u128 = Data::splat32(SIG);

fn main() {
    println!("{}", SPLAT >> 96);
    println!("{}", SPLAT as u64);
}
"#,
        "through-self",
    );
    assert_eq!(out, "1374389535\n5902958106164036895\n");
}

/// A `static` whose *fields* are `const fn` calls, which is where `zmij`'s table
/// lives: the aggregate is not a scalar, so the value the program reads is the one
/// the checker built from the initialiser.
#[test]
fn a_struct_static_with_const_fn_fields_is_built_from_them() {
    let out = same_as_rustc(
        r#"
struct Table {
    a: u64,
    b: u32,
}

impl Table {
    const fn pack(a: u8, b: u8) -> u64 {
        ((a as u64) << 8) | b as u64
    }

    const fn new() -> Table {
        Table { a: Self::pack(3, 4), b: Self::pack(5, 6) as u32 }
    }
}

static TABLE: Table = Table { a: Table::pack(1, 2), b: 7 };

fn main() {
    println!("{}", TABLE.a);
    println!("{}", TABLE.b);
    let made = Table::new();
    println!("{}", made.a);
    println!("{}", made.b);
}
"#,
        "struct-fields",
    );
    assert_eq!(out, "258\n7\n772\n1286\n");
}

/// A call to a function that is not a `const fn` is still not a constant
/// expression: that is the boundary the accepted call must not widen.
#[test]
fn a_call_to_a_plain_function_in_a_static_is_still_refused() {
    let (code, stderr) = refuse(
        r#"
fn double(x: u32) -> u32 {
    x * 2
}

static DOUBLED: u32 = double(21);

fn main() {
    println!("{}", DOUBLED);
}
"#,
        "plain-call",
    );
    assert_ne!(code, Some(0), "a call to a plain function was accepted:\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "with this build's code for it:\n{stderr}");
    assert!(
        stderr.contains("`DOUBLED` is initialised with a call"),
        "and the refusal names what it is:\n{stderr}"
    );
}

/// An array length **inside** the `const fn` reads `Self`, which is the impl's type
/// and not a module: `zmij`'s table is `[u8; if Self::ENABLE { f64::EXP_MASK as usize
/// + 1 } else { 0 }]` in the constructor, so the fold has to carry the type the body
/// is written in. Without it the length answered "`Self::ENABLE` is an associated
/// constant, and this build folds one only where the whole length is that path",
/// which is a sentence about the *declaration* pass meeting a *body*.
#[test]
fn an_array_length_inside_the_const_fn_names_the_impls_own_constant() {
    let out = same_as_rustc(
        r#"
struct Table {
    data: [u8; if Self::ENABLE { 4 } else { 0 }],
}

impl Table {
    const ENABLE: bool = true;
    const N: usize = if Self::ENABLE { 4 } else { 0 };

    const fn new() -> Table {
        Table { data: [7u8; if Self::ENABLE { 4 } else { 0 }] }
    }

    const fn filled() -> Table {
        Table { data: [9u8; Self::N] }
    }
}

struct Wide {
    data: [u16; Self::N * 2],
}

impl Wide {
    const N: usize = 3;

    const fn new() -> Wide {
        Wide { data: [5u16; Self::N * 2] }
    }
}

static TABLE: Table = Table::new();
static FILLED: Table = Table::filled();
static WIDE: Wide = Wide::new();

fn main() {
    println!("{} {}", TABLE.data.len(), TABLE.data[0]);
    println!("{} {}", FILLED.data.len(), FILLED.data[3]);
    println!("{} {}", WIDE.data.len(), WIDE.data[5]);
}
"#,
        "self-length",
    );
    assert_eq!(out, "4 7\n4 9\n6 5\n");
}

/// A `static` whose table a `const fn` **builds**, not just constructs: a `while`
/// that writes each element, which is how every lookup table in `zmij` is made.
/// The fold is an evaluator over the body, so a loop's condition, its index and
/// the writes to the array it fills all have to be values it holds — and a wrong
/// one prints a wrong table, which is why every element here is compared to
/// rustc's and not just the last.
#[test]
fn a_table_a_const_fn_builds_in_a_loop_is_the_table_rustc_builds() {
    let out = same_as_rustc(
        r#"
struct Table {
    data: [u8; 6],
}

impl Table {
    const ENABLE: bool = true;

    const fn new() -> Table {
        let mut data = [0u8; 6];
        let mut i = 0;
        while i < 6 && Self::ENABLE {
            if i == 3 {
                data[i] = 99;
            } else {
                data[i] = (i * 7 + 1) as u8;
            }
            i += 1;
        }
        Table { data }
    }
}

static TABLE: Table = Table::new();

fn main() {
    let mut at = 0;
    while at < 6 {
        println!("{}", TABLE.data[at]);
        at += 1;
    }
}
"#,
        "loop-table",
    );
    assert_eq!(out, "1\n8\n15\n99\n29\n36\n");
}

/// The arithmetic a table computes with: a compound assignment whose value is
/// already the desugared operation, `wrapping_add` at the receiver's own width,
/// and `len()` on an array this evaluation built. `n += 5; n *= 3` is 18 — a fold
/// that applies the operator a second time answers 147.
#[test]
fn compound_assignment_and_wrapping_methods_fold_to_rustcs_values() {
    let out = same_as_rustc(
        r#"
struct Table {
    data: [u16; 4],
    count: u32,
}

impl Table {
    const fn new() -> Table {
        let mut data = [0u16; 4];
        let mut i = 0;
        while i < data.len() {
            data[i] = (250u8).wrapping_add(i as u8) as u16;
            i += 1;
        }
        let mut count = 1u32;
        count += 5;
        count *= 3;
        Table { data, count }
    }
}

static TABLE: Table = Table::new();

fn main() {
    println!("{} {} {} {}", TABLE.data[0], TABLE.data[1], TABLE.data[3], TABLE.count);
}
"#,
        "wrapping",
    );
    assert_eq!(out, "250 251 253 18\n");
}

/// The three shapes a table generator reads its seeds with: a `const` declared
/// inside the body, `*ARR.as_ptr().add(k)` (which is `ARR[k]`), and a field of a
/// struct the body built — read and written. `zmij`'s `Pow10SignificandTable`
/// uses all three in one `const fn`.
#[test]
fn a_body_reads_its_seeds_through_a_pointer_and_writes_a_field() {
    let out = same_as_rustc(
        r#"
struct Pair {
    hi: u64,
    lo: u64,
}

const SEEDS: [u64; 4] = [10, 20, 30, 40];

struct Table {
    data: [u64; 3],
    pair: Pair,
}

impl Table {
    const fn new() -> Table {
        const STRIDE: usize = 2;
        let mut data = [0u64; 3];
        let mut i = 0;
        while i < 3 {
            data[i] = unsafe { *SEEDS.as_ptr().add(i % STRIDE) };
            i += 1;
        }
        let mut pair = Pair { hi: 1, lo: 2 };
        pair.hi += unsafe { *SEEDS.as_ptr().add(3) };
        pair.lo *= 5;
        data[0] += pair.hi;
        Table { data, pair }
    }
}

static TABLE: Table = Table::new();

fn main() {
    println!("{} {} {}", TABLE.data[0], TABLE.data[1], TABLE.data[2]);
    println!("{} {}", TABLE.pair.hi, TABLE.pair.lo);
}
"#,
        "pointer-seeds",
    );
    assert_eq!(out, "51 20 10\n41 10\n");
}

/// Two shapes `zmij`'s table generator needs that the first cut of the interpreter
/// got wrong, each pinned by a value rustc produced:
///
/// - `u128 * u128` is `2**64 * 2**64 = 2**128` in the middle of a 128-bit
///   multiply. The carrier is an `i128`, and folding the product as a *signed*
///   checked multiply answered "its value overflows an `i128`" for a program rustc
///   builds — so the bit-preserving operators are the unsigned operation at the
///   operand width.
/// - a field of a struct a `const fn` **returned** (`let p = make(); p.hi`) — the
///   field list is the callee's return type's.
#[test]
fn a_128_bit_multiply_and_a_returned_structs_fields_fold() {
    let out = same_as_rustc(
        r#"
struct Pair {
    hi: u64,
    lo: u64,
}

const fn mul(x: u128, y: u128) -> u128 {
    x * y
}

const fn make() -> Pair {
    Pair { hi: 3, lo: 4 }
}

const fn f() -> u128 {
    let big = mul(0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff);
    let p = make();
    (big >> 64) + (p.hi * 10 + p.lo) as u128
}

static R: u128 = f();

fn main() {
    println!("{}", R);
}
"#,
        "wide-mul",
    );
    assert_eq!(out, "18446744073709551648\n");
}
