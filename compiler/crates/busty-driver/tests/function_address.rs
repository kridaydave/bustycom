//! A function's address is a value this build stores and calls through.
//!
//! memchr's `unsafe_ifunc!` keeps one function pointer in a `AtomicPtr<()>` and
//! calls whatever it finds there: `detect as *mut ()` writes the address into a
//! static, and `core::mem::transmute::<*mut (), RealFn>(fun)(…)` calls it. Both
//! shapes were refused — the cast (`f as *const u8` and `f as usize` were
//! `E0605`), the `()` pointee (`a raw pointer to `()``), and the static
//! initialiser (``S` is initialised with `f` is not a constant`).
//!
//! What these tests pin is the **answer**, not the address: every program prints
//! a number its function computes, so a lowering that jumped into nothing would
//! print nothing at all, and one that answered a constant would have to know
//! every value here. The two controls are the types rustc refuses — a fat
//! pointer target and a `bool` target — and the `()` element a sequence must
//! keep refusing, which is the one place `()` as an element is admitted.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree and run it, answering the compile's exit
/// status, the compiler's stderr, and the program's stdout when it ran.
fn compile(source: &str, name: &str) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-fnaddr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), stderr, String::new());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    (ran.status.code(), stderr, stdout)
}

const THROUGH_A_POINTER: &str = r#"
fn double(x: u32) -> u32 { x * 2 }
fn add_ten(x: u32) -> u32 { x + 10 }

fn main() {
    let p = double as *mut ();
    let g: fn(u32) -> u32 = unsafe { core::mem::transmute(p) };
    println!("{}", g(21));

    let q = add_ten as *const ();
    let h: fn(u32) -> u32 = unsafe { core::mem::transmute(q) };
    println!("{}", h(32));

    let n = add_ten as *const () as usize;
    let k: fn(u32) -> u32 = unsafe { core::mem::transmute(n) };
    println!("{}", k(2));
}
"#;

#[test]
fn a_transmuted_address_calls_the_function_it_names() {
    let (status, stderr, stdout) = compile(THROUGH_A_POINTER, "transmute");
    assert_eq!(status, Some(0), "the program compiles and runs: {stderr}");
    assert_eq!(stdout, "42\n42\n12\n", "the calls reach the two functions, not a constant: {stdout:?}");
}

const STATIC_HOLDING_AN_ADDRESS: &str = r#"
fn double(x: u32) -> u32 { x * 2 }
fn add_ten(x: u32) -> u32 { x + 10 }

static SLOT: fn(u32) -> u32 = double;
static TABLE: [fn(u32) -> u32; 2] = [double, add_ten];

struct Holder { f: Option<fn(u32) -> u32>, n: u32 }
static HELD: Option<fn(u32) -> u32> = Some(add_ten);

fn main() {
    println!("{}", SLOT(21));
    println!("{}", TABLE[1](11));
    let g = SLOT;
    println!("{}", g(3));
    match HELD {
        Some(f) => println!("{}", f(1)),
        None => println!("none"),
    }
    let h: Holder = Holder { f: HELD, n: 4 };
    match h.f {
        Some(f) => println!("{} {}", f(h.n), h.n),
        None => println!("none"),
    }
}
"#;

#[test]
fn a_static_initialised_with_an_address_places_it_and_calls_through_it() {
    let (status, stderr, stdout) = compile(STATIC_HOLDING_AN_ADDRESS, "statics");
    assert_eq!(status, Some(0), "the program compiles and runs: {stderr}");
    assert_eq!(stdout, "42\n21\n6\n11\n14 4\n", "every stored address reaches its own function: {stdout:?}");
}

const REFUSED_FAT: &str = r#"
fn one() {}
fn main() {
    let _ = one as *const core::ffi::CStr;
}
"#;

const REFUSED_BOOL: &str = r#"
fn one() {}
fn main() {
    let _ = one as bool;
}
"#;

const UNIT_ELEMENTS: &str = r#"
fn main() {
    let mut v: Vec<()> = Vec::new();
    v.push(());
    v.push(());
    let mut inner: Vec<()> = Vec::new();
    inner.push(());
    let mut outer: Vec<Vec<()>> = Vec::new();
    outer.push(inner);
    let a = [(); 3];
    let o: Option<()> = Some(());
    let n: Option<()> = None;
    let c = v.iter().filter(|_| true).count();
    println!("{} {} {} {} {:?} {:?}", v.len(), outer.len(), a.len(), c, o, n);
}
"#;

#[test]
fn the_shapes_rustc_refuses_keep_refusing() {
    let (status, stderr, _) = compile(REFUSED_FAT, "fat");
    assert_ne!(status, Some(0), "an address is one word: rustc's E0606 on a fat target");
    assert!(stderr.contains("E0606"), "the refusal is the cast's own code: {stderr}");
    assert!(stderr.contains("invalid"), "and its own sentence: {stderr}");

    let (status, stderr, _) = compile(REFUSED_BOOL, "bool");
    assert_ne!(status, Some(0), "rustc's E0054 on `as bool`");
    assert!(stderr.contains("E0054"), "the refusal is the cast's own code: {stderr}");

}

/// `()` is an element of no bytes, which is what makes `AtomicPtr::<()>` — the
/// holder memchr's dispatch reads — a row this build lays out. The widening that
/// comes with it is rustc's too, so it is pinned at rustc's own values rather
/// than left to whatever a zero-byte slot does: `Vec<()>`, `Vec<Vec<()>>`,
/// `[(); N]`, `Option<()>` and a chain over a `Vec<()>`.
#[test]
fn a_unit_element_is_laid_out_as_rustc_lays_it_out() {
    let (status, stderr, stdout) = compile(UNIT_ELEMENTS, "units");
    assert_eq!(status, Some(0), "the program compiles and runs: {stderr}");
    assert_eq!(stdout, "2 1 3 2 Some(()) None\n", "every count is the length rustc answers: {stdout:?}");
}
