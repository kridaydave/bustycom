//! A method read as a value.
//!
//! `S::get` for `fn get(&self)` is a function item whose first parameter is the
//! receiver the method declared, so it can be stored, called, and passed where a
//! `fn(&S) -> _` is wanted. memchr writes
//! `let topos = <<V as Vector>::Eq as CmpEq>::Mask::first_offset;` at
//! `src/arch/generic/memchr.rs:154` — a method of an associated type, read
//! through a doubly-qualified path — and this build refused it as
//! "an associated function read as a value".
//!
//! What these tests pin is the **answer**: every program prints what rustc
//! prints, so an item whose address never reached its body would print nothing
//! at all. The two boundaries beside it are rustc's own: `value.method` is
//! `E0615` (a method is not a field), and a *generic* method's address is one
//! instantiation's, which a written name does not settle.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree and run it, answering the compile's exit
/// status, the compiler's stderr, and the program's stdout when it ran.
fn compile(source: &str, name: &str, backend: Option<&str>) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-method-value-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file);
    if let Some(backend) = backend {
        command.env("BUSTY_BACKEND", backend);
    }
    let compiled = command.output().expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), stderr, String::new());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    (ran.status.code(), stderr, stdout)
}

const METHODS_AS_VALUES: &str = r#"
trait Get {
    fn get(&self) -> i64;
}

struct S {
    n: i64,
}

impl Get for S {
    fn get(&self) -> i64 {
        self.n
    }
}

impl S {
    fn bump(&mut self, by: i64) -> i64 {
        self.n = self.n + by;
        self.n
    }

    fn add(&self, by: i64) -> i64 {
        self.n + by
    }

    fn into_n(self) -> i64 {
        self.n
    }
}

trait Word {
    fn word(self) -> usize;
}

impl Word for u16 {
    fn word(self) -> usize {
        self as usize
    }
}

fn apply(f: fn(&S) -> i64, s: &S) -> i64 {
    f(s)
}

fn getter() -> fn(&S) -> i64 {
    S::get
}

fn main() {
    let mut s = S { n: 3 };
    // An inherent method whose receiver is a borrow this build writes: the
    // stored item takes the receiver as its first argument.
    let bump = S::bump;
    println!("{}", bump(&mut s, 2));
    // `&self`, and the three spellings that name one method.
    let add = S::add;
    println!("{}", add(&s, 10));
    println!("{}", apply(S::get, &s));
    println!("{}", apply(<S as Get>::get, &s));
    println!("{}", getter()(&s));
    // A receiver taken by value: the item's first parameter is the struct.
    let into_n = S::into_n;
    println!("{}", into_n(S { n: 4 }));
    // A primitive's trait method, reached through the type's name.
    let word = u16::word;
    println!("{}", word(9));
}
"#;

#[test]
fn a_method_read_as_a_value_is_the_methods_address() {
    let (status, stderr, stdout) = compile(METHODS_AS_VALUES, "methods", None);
    assert_eq!(status, Some(0), "the program compiles and runs: {stderr}");
    assert_eq!(stdout, "5\n15\n5\n5\n5\n4\n9\n", "every item calls its own method: {stdout:?}");
}

/// The LLVM arm emits the same call through a module an assembler reads, so a
/// function item of a *method* has to reach that arm as the same address. The
/// test says so when the host has no assembler rather than reading green on a
/// program the arm never saw.
#[test]
fn a_methods_address_survives_the_llvm_backend() {
    let (status, stderr, stdout) = compile(METHODS_AS_VALUES, "methods-llvm", Some("llvm"));
    if status != Some(0) && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm's text was not exercised:\n{stderr}");
        return;
    }
    assert_eq!(status, Some(0), "the LLVM arm took the same program: {stderr}");
    assert_eq!(stdout, "5\n15\n5\n5\n5\n4\n9\n", "and the same answers: {stdout:?}");
}

/// `value.method` asks for a field, and a method is not one: rustc's E0615 says
/// so and points at the parentheses that make it a call.
const METHOD_TAKEN_AS_A_FIELD: &str = r#"
struct S {
    n: i64,
}

impl S {
    fn get(&self) -> i64 {
        self.n
    }
}

fn main() {
    let s = S { n: 3 };
    let f = s.get;
    println!("{}", f(&s));
}
"#;

#[test]
fn a_method_taken_off_a_value_is_rustc_s_e0615() {
    let (status, stderr, _) = compile(METHOD_TAKEN_AS_A_FIELD, "field-shape", None);
    assert_ne!(status, Some(0), "a method is not a field: {stderr}");
    assert!(stderr.contains("error[E0615]"), "rustc's own code: {stderr}");
    assert!(
        stderr.contains("attempted to take value of method `get` on type `S`"),
        "and rustc's own sentence: {stderr}"
    );
}

/// A method with type parameters is one address per instantiation, and a written
/// name has no arguments to settle which. rustc asks the context for them; this
/// build refuses by name rather than emitting one instantiation's address for
/// all of them.
const GENERIC_METHOD_AS_A_VALUE: &str = r#"
struct W<T> {
    v: T,
}

impl<T: Copy> W<T> {
    fn get(&self) -> T {
        self.v
    }
}

fn main() {
    let f = W::get;
    println!("{}", f(&W { v: 3u8 }));
}
"#;

#[test]
fn a_generic_method_used_as_a_value_is_refused_by_name() {
    let (status, stderr, _) = compile(GENERIC_METHOD_AS_A_VALUE, "generic", None);
    assert_ne!(status, Some(0), "one address cannot stand for every instantiation: {stderr}");
    assert!(stderr.contains("error[BUSTY002]"), "the refusal is the surface's own code: {stderr}");
    assert!(
        stderr.contains("a generic method used as a value (`W::get`)"),
        "and names the construct and the path the program wrote: {stderr}"
    );
    assert!(
        !stderr.contains("no associated function or constant named"),
        "the method exists, so the refusal may not claim it does not: {stderr}"
    );
}

/// The impl's own parameters settled on the qualifier are a written list too:
/// `Wrap::<i64>::get` names one instantiation, and its address is that one's.
/// rustc accepts the turbofish on the type segment and prints the method's
/// value for both a receiver method and an associated function.
const EXPLICIT_INSTANTIATION_AS_A_VALUE: &str = r#"
struct Wrap<T>(T);

impl<T: Copy> Wrap<T> {
    fn get(&self) -> T {
        self.0
    }

    fn make(v: T) -> T {
        v
    }
}

fn main() {
    let w = Wrap(5i64);
    let f = Wrap::<i64>::get;
    println!("{}", f(&w));
    let g = Wrap::<i64>::make;
    println!("{}", g(7i64));
}
"#;

#[test]
fn a_generic_method_with_written_type_arguments_is_its_instantiation() {
    let (status, stderr, stdout) = compile(EXPLICIT_INSTANTIATION_AS_A_VALUE, "explicit", None);
    assert_eq!(status, Some(0), "the explicit instantiation compiles and runs: {stderr}");
    assert_eq!(stdout, "5\n7\n", "both items call the instantiation the qualifier wrote: {stdout:?}");
    assert!(!stderr.contains("has no type arguments to settle which"), "the old refusal is absent: {stderr}");
}
