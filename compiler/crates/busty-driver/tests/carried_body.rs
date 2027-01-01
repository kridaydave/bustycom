//! A dependency's generic item, **called**: its body crosses in the side file and
//! the dependent compiles the instantiation itself.
//!
//! Every case here is a program, through `--extern`, with the dependency built the
//! way cargo builds one (`--emit=dep-info,metadata,link`). The shapes are separated
//! one per file because a refusal on line one hides every line after it:
//!
//! * a carried body prints what the library's own body computes — the acceptance,
//!   and the byte-for-byte answer rustc gives;
//! * a body this format does not spell (a tuple aggregate) is **withheld**, and a
//!   call to it is refused by name rather than compiled from half a body;
//! * a carried body instantiated at a type that **owns storage it does not return**
//!   is refused at the instantiation: this format carries no release, and a body
//!   that leaked a library's buffer would be a wrong answer where rustc runs.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The reference: the toolchain rustc, which a program using a carried body has to
/// agree with byte for byte.
fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-carried-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The dependency of every case below: three generic bodies this format spells, one
/// it does not, and nothing else. `make_pair` is a body **rustc accepts** and this
/// build withholds — the neighbour that proves the withholding is the format's
/// limitation and not the body's status as a program.
const DEP: &str = "\
pub fn ident<T>(value: T) -> T { value }
pub fn take<T>(a: T, b: T) -> T { let x = a; x }
pub fn keep<T>(value: T) { let _held = value; }
fn helper() {}
pub fn make_pair<T: Copy>(value: T) -> (T, T) { let _s = \"withheld\"; (value, value) }
pub fn pick<T>(value: T) -> T { let next = |n: u64| n + 1; let _ = next(1); value }

pub struct Tag(pub u64);

impl Tag {
    pub fn bump(&mut self, by: u64) { self.0 += by; }
    pub fn keep_it<T>(&self, value: T) -> T { value }
}

pub trait Tagged {
    fn tagged<T>(&self, value: T) -> T;
}

impl Tagged for Tag {
    fn tagged<T>(&self, value: T) -> T { value }
}

pub trait Pick {
    fn flag(&self) -> bool;
    fn yes(&self) -> u64;
    fn no(&self) -> u64;
}

impl Pick for u8 {
    fn flag(&self) -> bool { *self == 11u8 }
    fn yes(&self) -> u64 { 11 }
    fn no(&self) -> u64 { 0 }
}

pub fn choose<T: Pick>(v: T) -> u64 {
    if v.flag() { v.yes() } else { v.no() }
}

pub fn above<T: Pick>(n: i64, v: T) -> u64 {
    if n > 5 { v.yes() } else { v.no() }
}

pub fn larger<T: Pick>(a: i64, b: i64, v: T) -> u64 {
    if a > b { v.yes() } else { v.no() }
}

pub fn early<T: Copy>(flag: bool, a: T, b: T) -> T {
    if flag {
        return a;
    }
    b
}

pub fn pick_pair<T: Copy>(flag: bool, a: T, b: T) -> T {
    let x = a;
    let y = b;
    if flag {
        return x;
    }
    y
}

pub fn twice(n: u64) -> u64 {
    n + n
}

pub fn via<T: Pick>(v: T) -> u64 {
    twice(v.yes())
}

pub fn identity<T>(v: T) -> T {
    v
}

pub fn calls_a_template<T: Pick>(v: T) -> u64 {
    identity(v.yes())
}

pub fn relay<T>(v: T) -> T {
    identity(v)
}

pub struct Pair(pub u64);

impl Pair {
    pub fn scale(&self, n: u64) -> u64 {
        self.0 * n
    }

    pub fn keep_it<T>(&self, v: T) -> T {
        v
    }
}

pub fn through_method<T: Pick>(pair: &Pair, v: T) -> u64 {
    pair.scale(v.yes())
}

pub fn through_generic_method<T: Pick>(pair: &Pair, v: T) -> u64 {
    pair.keep_it(v.yes())
}

pub fn literal<T: Copy>(v: T) -> u64 {
    let _ = v;
    7
}

pub fn early_literal<T: Copy>(flag: bool, v: T) -> u64 {
    let _ = v;
    if flag {
        return 1;
    }
    2
}

pub fn magnitude<T: Pick>(v: T) -> u64 {
    if v.flag() {
        panic!(\"negative input\");
    } else {
        v.no()
    }
}
pub struct Counter {
    pub n: u64,
}

pub struct Machine {
    pub counter: Counter,
}

pub fn bump(target: &mut Counter, by: u64) {
    target.n = target.n + by;
}

pub fn count_of<T>(held: T, counter: &Counter) -> u64 {
    let _ = held;
    counter.n
}

impl Machine {
    pub fn new() -> Machine {
        Machine { counter: Counter { n: 0 } }
    }

    pub fn keep_and_bump<T>(&mut self, held: T, by: u64) {
        let _kept = held;
        bump(&mut self.counter, by);
    }

    pub fn value(&self) -> u64 {
        self.counter.n
    }
}

pub struct Wall(pub u64);

impl core::iter::Extend<u8> for Wall {
    fn extend<I: IntoIterator<Item = u8>>(&mut self, items: I) {
        for item in items { self.0 += (item as u64) / (item as u64); }
    }
}
";

/// Build the dependency and return its output directory.
fn dependency(dir: &PathBuf) -> PathBuf {
    dependency_of(dir, DEP)
}

/// The same, for one case's own dependency: the ownership question is asked of
/// bodies this file's shared `DEP` does not need, and a case that measured the
/// release rule should carry the whole dependency it measured.
fn dependency_of(dir: &PathBuf, source: &str) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

/// Build a binary against that dependency and run it, returning its stdout.
fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The same program, but handing back the **run's** stderr: a panic writes its frame
/// there, and the compile never sees it, so `program`'s third value would be empty.
fn program_stderr(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, String::new(), stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// The side file is written beside the image, and it names the carried items and
/// the withheld one — a dependent reads this file and no other for a body.
#[test]
fn the_side_body_file_carries_what_the_image_withholds() {
    let dir = scratch("side");
    let out = dependency(&dir);
    let side = out.join("libdep.bmeta");
    assert!(side.exists(), "the side body file is written beside the image: {}", side.display());
    let text = std::fs::read_to_string(&side).expect("readable");
    assert!(text.starts_with("BUSTYBODY38\n"), "the file names its own format and version: {text}");
    assert!(text.contains("body\tident\t1\tparam:0"), "a carried body, with its parameter list: {text}");
    assert!(text.contains("body\ttake\t2\tparam:0"), "and one with two value parameters: {text}");
    assert!(text.contains("block\t0\n"), "every body is blocks, in index order: {text}");
    let withheld = text
        .lines()
        .find(|line| line.starts_with("withheld\tmake_pair\t"))
        .unwrap_or_else(|| panic!("the body this format cannot spell is withheld by name: {text}"));
    assert!(withheld.contains("an operand that is not a value read out of a local"), "and by reason: {withheld}");
    // The image publishes the carried items as functions, and withholds the other.
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(image.lines().any(|line| line.starts_with("fn\tident\t\t-\t-\tparam:0")), "a carried fn is published: {image}");
    assert!(image.lines().any(|line| line.starts_with("fn\ttake\t\t-\t-\tparam:0,param:0")), "and so is its neighbour: {image}");
    assert!(image.lines().any(|line| line == "withheld\tmake_pair\tgeneric"), "the unspelled body stays withheld: {image}");
    assert!(!image.lines().any(|line| line.starts_with("fn\tmake_pair\t")), "and is not published: {image}");
}

/// The acceptance: a program that **calls** a dependency's generic items prints what
/// rustc prints for the same program.
#[test]
fn a_program_calls_a_dependencys_generic_function() {
    let dir = scratch("call");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {}\", dep::ident(3u64), dep::take(7u64, 9u64));\n\
             dep::keep(5i32);\n\
             println!(\"{}\", dep::ident(\"hello\"));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "3 7\nhello\n", "which is what rustc prints for it");
}

/// A generic function whose only use of its type parameter is behind a reference
/// (`fn hint<I>(iter: &I)`): its signature spells `&param:0`, which must still
/// classify it as carried. Recorded as an ordinary external instead, its empty
/// metadata symbol reached the dependent's object and the linker rejected the
/// symbol table.
#[test]
fn a_generic_function_behind_a_borrowed_parameter_is_carried() {
    let dep = "\
pub fn hint<I>(iter: &I) -> u64 {
    let _ = iter;
    7
}

pub fn go<I: IntoIterator<Item = u64>>(items: I) -> u64 {
    let it = items.into_iter();
    hint(&it)
}
";
    agrees_with_rustc(
        dep,
        "fn main() {\n    println!(\"{} {}\", dep::hint(&5u64), dep::go(vec![1u64, 2, 3]));\n}\n",
        "borrowed-generic-param",
    );
}

/// Moving an `Option<K>` payload into a tuple must clear the payload's drop flag.
/// The template for an open `K` guards the payload with a drop flag; a move that
/// does not clear it leaves the returned tuple owning a buffer the closing drop
/// frees — a double free the runtime reports.
#[test]
fn a_carried_body_clears_the_drop_flag_of_a_moved_payload() {
    let dep = "\
pub fn pair<K: Clone>(x: Option<K>) -> Option<(K, K)> {
    match x {
        Some(key) => {
            let value = key.clone();
            Some((key, value))
        }
        None => None,
    }
}
";
    agrees_with_rustc(
        dep,
        "fn main() {\n    let p = dep::pair(Some(\"hello\".to_owned())).unwrap();\n    println!(\"{} {}\", p.0, p.1);\n}\n",
        "moved-option-payload",
    );
}

/// A body with a **branch** crosses and runs: `if` lowers to blocks, a switch and a
/// join, and those three are what the side file spells now — so a body with control
/// flow is carried instead of withheld.
///
/// This is `zmij`'s `Buffer::format` shape: `if cond { a } else { b }` where both
/// arms call a method a declared bound promised and the join returns the value.
#[test]
fn a_program_calls_a_dependencys_generic_function_with_a_branch() {
    let dir = scratch("branch");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    let carried = side
        .lines()
        .find(|line| line.starts_with("body\tchoose\t"))
        .unwrap_or_else(|| panic!("a body with a branch is carried, not withheld: {side}"));
    assert_eq!(carried, "body\tchoose\t1\tu64", "with its parameter list and its return type: {side}");
    assert!(side.contains("switch\t"), "and the branch it takes is a record: {side}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {}\", dep::choose(11u8), dep::choose(3u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "11 0\n", "which is what rustc prints for it");
}

/// A **comparison** in a carried body — the condition of nearly every `if` a body
/// writes — crosses with both of its operand shapes: a local against an integer
/// constant, and a local against a local.
///
/// The constant keeps its own type in the side file rather than taking its
/// neighbour's, because a shift's right side is not always its left's.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_compares() {
    let dir = scratch("compare");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        side.lines().any(|line| line.starts_with("body\tabove\t")),
        "a body whose condition is a comparison is carried, not withheld: {side}"
    );
    assert!(side.contains("binary\t"), "and the operator is a record of its own: {side}");
    assert!(side.contains("\t>\tl"), "with the local side the body writes: {side}");
    assert!(side.contains("\ti5:i64"), "and the constant with its own type: {side}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {} {}\", dep::above(9, 3u8), dep::above(1, 3u8), dep::larger(3, 2, 3u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "11 0 11\n", "which is what rustc prints for it");
}

/// A **bare `return` inside an arm** crosses, which is how a real generic function
/// exits early: the arm that returns leaves an `if` with no `else`, and the value
/// that arm falls through with is `()`.
///
/// The first program is the one-local shape and the second is two locals, because
/// they arrive by the same row and a fix that closed one and not the other would
/// be two mechanisms wearing one sentence.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_returns_early() {
    let dir = scratch("early");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    for item in ["early", "pick_pair"] {
        assert!(
            side.lines().any(|line| line.starts_with(&format!("body\t{item}\t"))),
            "a body with a bare `return` in an arm is carried, not withheld: {side}"
        );
    }
    assert!(side.contains("unit\t"), "and the arm it falls through with is a record: {side}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {}\", dep::early(true, 1u8, 2u8), dep::early(false, 1u8, 2u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the one-local shape builds and runs:\n{stderr}");
    assert_eq!(stdout, "1 2\n", "which is what rustc prints for it");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {}\", dep::pick_pair(true, 3u8, 4u8), dep::pick_pair(false, 3u8, 4u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the two-local shape builds and runs:\n{stderr}");
    assert_eq!(stdout, "3 4\n", "which is what rustc prints for it");
}

/// A **plain call** as an rvalue crosses: almost every real body calls a free
/// function, and a format that carried a call only when a declared bound promised
/// it carried a fraction of what the library writes.
///
/// It is a different record from a bound call — that one names a row of a trait's
/// declaration and no `DefId` at all, while this one names the path the image
/// publishes and the dependent resolves it to the def the image registers.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_calls_a_plain_function() {
    let dir = scratch("plain-call");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        side.lines().any(|line| line.starts_with("body\tvia\t")),
        "a body that calls an ordinary function is carried, not withheld: {side}"
    );
    assert!(side.contains("call\t"), "and the call is a record of its own: {side}");
    assert!(side.contains("\ttwice\t"), "naming the callee's published path: {side}");
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::via(3u8));\n}\n");
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "22\n", "which is what rustc prints for it");
}

/// A call whose callee is a **template** crosses: the file carries the type
/// arguments the callee is instantiated at, and the dependent mints the clone the
/// way it mints one for a local generic call.
///
/// The type arguments are **observed, not guessed** — the declaring crate's checker
/// settled them when it checked the body, so no argument here has to be inferred at
/// the instantiation, and nothing can pick a default.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_calls_a_template() {
    let dir = scratch("template-call");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        side.lines().any(|line| line.starts_with("body\tcalls_a_template\t")),
        "a body that calls a template is carried, not withheld: {side}"
    );
    let call = side
        .lines()
        .find(|line| line.starts_with("call\t") && line.contains("\tidentity\t"))
        .unwrap_or_else(|| panic!("the call names the callee's path: {side}"));
    assert!(call.contains("u64"), "and the type it is instantiated at: {call}");
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::calls_a_template(3u8));\n}\n");
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "11\n", "which is what rustc prints for it");
    // The type argument may be one of the body's own parameters: here the call is
    // `identity::<T>` and the dependent substitutes its instantiation's argument.
    assert!(
        side.lines().any(|line| line.starts_with("body\trelay\t")),
        "a call at the body's own parameter is carried too: {side}"
    );
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::relay(5u64));\n}\n");
    assert_eq!(code, Some(0), "the parameter-typed call builds and runs:\n{stderr}");
    assert_eq!(stdout, "5\n", "which is what rustc prints for it");
}

/// A call to a **method of a type** crosses — the third kind of callee, and the
/// one `zmij`'s `Buffer::format` needs to install (`self.format_finite(f)`, an
/// inherent method the image publishes as a `method Buffer format_finite` row and
/// not as a `fn` under the crate root).
///
/// Two shapes: a method with no parameters of its own, and a **generic method**
/// whose own type arguments cross as a `call`'s do.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_calls_a_method() {
    let dir = scratch("method-call");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    for item in ["through_method", "through_generic_method"] {
        assert!(
            side.lines().any(|line| line.starts_with(&format!("body\t{item}\t"))),
            "a body that calls a method is carried, not withheld: {side}"
        );
    }
    assert!(side.contains("methodcall\t"), "and the call is a record of its own: {side}");
    assert!(side.contains("\tPair\tscale\t"), "naming the type and the method: {side}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             let pair = dep::Pair(3);\n\
             println!(\"{} {}\", dep::through_method(&pair, 1u8), dep::through_generic_method(&pair, 7u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "33 11\n", "which is what rustc prints for it");
}

/// A body that **returns a constant** crosses — `let x = 5;`, `return 7` — which
/// is ordinary code in every crate: the value is spelled with its type, so a reader
/// cannot default it to something the library did not write.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_returns_a_constant() {
    let dir = scratch("constant");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    for item in ["literal", "early_literal"] {
        assert!(
            side.lines().any(|line| line.starts_with(&format!("body\t{item}\t"))),
            "a body whose return is a constant is carried, not withheld: {side}"
        );
    }
    assert!(side.contains("const\t"), "and the constant is a record of its own: {side}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n\
             println!(\"{} {} {}\", dep::literal(1u8), dep::early_literal(true, 1u8), dep::early_literal(false, 1u8));\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "7 1 2\n", "which is what rustc prints for it");
}

/// A body with a **run-time panic site** crosses, and the frame it prints is the
/// library's: the place is a fact about the library's source, so it crosses in the
/// side file with the message rather than being invented here.
///
/// The arm that does not panic prints rustc's value, and the arm that does ends the
/// process with rustc's status (101) — which is the whole of the comparison, because
/// rustc's own frame carries a thread id no two builds agree on.
#[test]
fn a_program_calls_a_dependencys_generic_function_that_panics() {
    let dir = scratch("panic");
    let out = dependency(&dir);
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        side.lines().any(|line| line.starts_with("body\tmagnitude\t")),
        "a body with a panic site is carried, not withheld: {side}"
    );
    assert!(side.contains("panic\t"), "and the site is a record of its own: {side}");
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::magnitude(3u8));\n}\n");
    assert_eq!(code, Some(0), "the arm that does not panic runs:\n{stderr}");
    assert_eq!(stdout, "0\n", "and prints what rustc prints for it");
    let (code, stdout, stderr) = program_stderr(&dir, &out, "fn main() {\n    println!(\"{}\", dep::magnitude(11u8));\n}\n");
    assert_eq!(code, Some(101), "the arm that panics ends the process with rustc's status: {stderr}");
    assert_eq!(stdout, "", "and prints nothing first: {stdout}");
    assert!(stderr.contains("panicked at"), "the frame is rustc's shape:\n{stderr}");
    assert!(stderr.contains("negative input"), "with the library's own message:\n{stderr}");
    assert!(stderr.contains("dep.rs:"), "and the place the library resolved, not a null:\n{stderr}");
    assert!(!stderr.contains("(null)"), "the place is a path and a position, not the empty pointer:\n{stderr}");
}

/// The neighbour: a body this format does not spell is refused **by name** at the
/// call, not compiled from part of itself.
#[test]
fn a_body_the_format_cannot_spell_is_refused_by_name() {
    let dir = scratch("withheld");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{:?}\", dep::make_pair(2u64));\n}\n");
    assert_ne!(code, Some(0), "the call is refused, not answered: {stdout}");
    assert!(
        stderr.contains("`dep::make_pair` is a generic function `dep` declares"),
        "the refusal names the item and the crate:\n{stderr}"
    );
}

/// A generic item's body is **checked** here whether or not it can be carried, and
/// checking one lowers it: a closure inside lands in the store as a body this crate
/// never emits, because it belongs to a template the *dependent* emits. `pick` is that
/// shape, and it is in `DEP`, so every test in this file builds a dependency the
/// emission check would accuse of `BUSTY001 a body was lowered and never emitted` if it
/// were handed a body count read *after* the carry walk rather than before it.
///
/// That refusal is a real regression this mechanism caused once — `proc-macro2`
/// went from compiled to refused, census 12 → 11 — and the census, not any lane
/// here, is what caught it.
#[test]
fn a_generic_items_checked_body_owes_the_crate_no_object() {
    let dir = scratch("closure-body");
    let out = dependency(&dir);
    assert!(out.join("libdep.rlib").exists(), "the dependency compiled, closure and all");
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(
        !image.lines().any(|line| line.starts_with("withheld\tpick\t")),
        "a body whose closure crossed is carried, not withheld: {image}"
    );
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file");
    assert!(side.lines().any(|line| line.starts_with("body\tpick\t")), "the body crossed: {side}");
    assert!(side.lines().any(|line| line.starts_with("closureval\t")), "with the closure it builds: {side}");
}

/// A **method** that declares its own type parameters is the same mechanism one
/// position wider: the image carries the method's parameter list, so the dependent
/// can write the call, and the body crosses under `<Self>::<name>`.
///
/// Two shapes in one program because they resolve through two different tables — an
/// inherent method of a carried type and a method of a trait the dependency declares
/// and implements — and the third line is the non-generic neighbour that must keep
/// building, so a change that broke the ordinary path fails here.
#[test]
fn a_program_calls_a_dependencys_generic_method() {
    let dir = scratch("method");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "use dep::Tagged;\n\
         fn main() {\n\
             let mut tag = dep::Tag(1);\n\
             tag.bump(2);\n\
             println!(\"{} {} {}\", tag.keep_it(7u64), tag.tagged(9u64), tag.0);\n\
         }\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "7 9 3\n", "which is what rustc prints for it");
}

/// The method's own parameters are on the record, and its body is in the side file
/// under the path the record is named by — the two facts that make the call above
/// writable at all.
#[test]
fn the_image_carries_a_methods_own_type_parameters() {
    let dir = scratch("method-image");
    let out = dependency(&dir);
    let image = std::fs::read_to_string(out.join("libdep.rmeta")).expect("the image");
    assert!(
        image.lines().any(|line| line.starts_with("method\tTag\tkeep_it\t") && line.contains("\t-\t&self\t&Tag,param:0\tparam:0\t")),
        "the inherent method carries one parameter of its own: {image}"
    );
    assert!(
        image.lines().any(|line| line.starts_with("trait-method\t") && line.contains("\tTag\ttagged\t") && line.contains("\t-\t&self\tparam:0\tparam:0\t")),
        "and so does the trait method: {image}"
    );
    let side = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    // `<Self>::<name>` **and the item's own symbol**: a path alone is not unique —
    // one type may have six `fn extend`, one per `impl Extend<_> for` it — and a
    // file keyed by path alone answers a dependent with whichever impl was walked
    // first. The symbol is what makes the key name this method and no other.
    assert!(side.contains("body\tTag::keep_it#busty_dep_"), "the body is filed under `<Self>::<name>#<symbol>`: {side}");
    assert!(side.contains("body\tTag::tagged#busty_dep_"), "and the trait method's: {side}");
}

/// The risk this mechanism is worth a careful unit for: a generic method whose body
/// the side file **cannot** carry is withheld by name, and the writer's own reason
/// reaches the dependent's sentence. Publishing the row would let the call resolve
/// and fail at the instantiation, which names the wrong layer.
///
/// `Extend::extend` is the shape the field's crates write — `proc-macro2`'s
/// `impl Extend<TokenTree> for TokenStream`, which `quote` calls at
/// `to_tokens.rs:275`. rustc builds and runs this program, so a refusal is the
/// honest answer and an `E0599` would be a false one.
#[test]
fn a_generic_methods_body_that_cannot_carry_is_withheld_by_name() {
    let dir = scratch("method-withheld");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let mut wall = dep::Wall(1);\n    wall.extend(core::iter::once(3u8));\n    println!(\"{}\", wall.0);\n}\n",
    );
    assert_ne!(code, Some(0), "the call is refused, not answered: {stdout}");
    assert!(
        stderr.contains("`dep` exports `Wall::extend`, which is a generic item whose side body file carries no body for it"),
        "the refusal names the item, the crate and the layer:\n{stderr}"
    );
    assert!(
        stderr.contains("a division or remainder, whose zero divisor this build cannot report across a crate boundary"),
        "and the statement of the body that stopped it:\n{stderr}"
    );
}

/// A carried body instantiated at a type that owns storage releases it through the
/// carried drop: the body is no longer refused at the instantiation.
#[test]
fn an_instantiation_that_owns_a_value_is_released() {
    let dir = scratch("leak");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    dep::keep(String::from(\"held\"));\n}\n");
    assert_eq!(code, Some(0), "the instantiation is compiled and runs:\n{stderr}");
    assert_eq!(stdout, "", "and prints nothing");
}

/// The dependency the two ownership cases share: `hand` hands its argument on and
/// nothing else, `maybe` hands it on under `if flag` and returns without touching it
/// otherwise.
const MOVES: &str = "\
pub fn hand<T>(value: T) -> u64 { core::mem::drop(value); 1 }
pub fn maybe<T>(flag: bool, value: T) -> u64 { if flag { core::mem::drop(value); } 2 }
";

/// A local moved out on one path and left held on the other is released on the
/// path that returns: the carried drop's flag tells the two apart.
#[test]
fn an_owning_local_moved_on_one_path_only_is_released() {
    let dir = scratch("moved-once");
    let out = dependency_of(&dir, MOVES);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::maybe(true, String::from(\"held\")));\n}\n");
    assert_eq!(code, Some(0), "the instantiation is compiled and runs:\n{stderr}");
    assert_eq!(stdout, "2\n", "and prints rustc's answer");
}

/// A local every path moves out is not a local that owns anything at the end: the
/// argument is handed to the callee, and nothing is left for this frame to release.
/// `hand` is `sink(value)` and nothing else, so the only path there is moves it.
#[test]
fn an_owning_local_moved_out_on_every_path_is_carried() {
    let dir = scratch("moved-always");
    let out = dependency_of(&dir, MOVES);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::hand(String::from(\"held\")));\n}\n");
    assert_eq!(code, Some(0), "the instantiation is carried and runs:\n{stderr}");
    assert_eq!(stdout, "1\n", "which is what rustc prints for it");
}

/// The same item at a type that owns nothing is the case that **does** run, so the
/// refusal above is about the type and not about the item.
#[test]
fn the_same_item_at_an_inert_type_runs() {
    let dir = scratch("inert");
    let out = dependency(&dir);
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    dep::keep(5u64);\n    println!(\"kept\");\n}\n");
    assert_eq!(code, Some(0), "it builds and runs:\n{stderr}");
    assert_eq!(stdout, "kept\n");
}

/// The side file is read **when an instantiation needs it**, and not before: a
/// dependent that never calls a generic item of the dependency compiles with that
/// dependency's body file replaced by garbage, which is the instrument — a read that
/// happened would have to notice.
///
/// This is the representation's whole reason. An image is read by every dependent
/// that links the crate; a body may not be, or a crate's generic code would be paid
/// for in the peak of every program that links it.
#[test]
fn the_side_file_is_read_only_when_an_instantiation_needs_it() {
    let dir = scratch("lazy");
    let out = dependency(&dir);
    let side = out.join("libdep.bmeta");
    assert!(side.exists(), "the dependency wrote one");
    std::fs::write(&side, "not a body file at all\n").expect("overwrite the side file");

    // A program that calls nothing generic: the dependency's body file is never opened.
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"concrete\");\n}\n");
    assert_eq!(code, Some(0), "a dependent that calls no generic item does not read the file:\n{stderr}");
    assert_eq!(stdout, "concrete\n");

    // The same tree, one call later: the file is opened, and an unreadable one is a
    // refusal by name rather than a body compiled from nothing.
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::ident(3u64));\n}\n");
    assert_ne!(code, Some(0), "the call needs the file and says so: {stdout}");
    // The file is refused **by name, with the file's path and what was wrong with
    // it**: one unreadable record refuses the whole file, so a sentence naming the
    // item it happened to be reading would send its reader to the wrong place.
    assert!(
        stderr.contains("side body file") && stderr.contains("libdep.bmeta") && stderr.contains("cannot be read"),
        "the refusal names the file and that it could not be read:\n{stderr}"
    );
}

/// A **default** method a trait writes is carried across the crate boundary: the
/// dependent that calls it through a local impl runs the declaration's body.
#[test]
fn a_traits_default_body_runs_in_the_dependent() {
    let dir = scratch("default-body");
    std::fs::create_dir_all(dir.join("out")).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), "pub trait G { fn d(&self) -> u8 { 3 } }\nimpl G for u8 {}\npub fn f<T: G>(x: T) -> u8 { x.d() }\n").expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2021".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        dir.join("out").as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    let out = dir.join("out");
    let (code, stdout, stderr) = program(&dir, &out, "fn main() {\n    println!(\"{}\", dep::f(7u8));\n}\n");
    assert_eq!(code, Some(0), "the default body is carried and runs:\n{stderr}");
    assert_eq!(stdout, "3\n");
}

/// A provided trait body that formats a value crosses too: a string literal and
/// a `String` viewed as text are carried ops, so the dependent's local impl calls
/// the declaration's body instead of refusing it as bodyless.
#[test]
fn a_traits_provided_body_using_format_runs_in_the_dependent() {
    let dir = scratch("provided-format");
    let out = dependency_of(
        &dir,
        "pub trait Greet {\n    fn who(&self) -> String;\n    fn greet(&self) -> String { format!(\"hi {}\", self.who()) }\n}\n",
    );
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "use dep::Greet;\nstruct L;\nimpl Greet for L { fn who(&self) -> String { String::from(\"local\") } }\nfn main() { println!(\"{}\", L.greet()); }\n",
    );
    assert_eq!(code, Some(0), "the provided body crosses and runs:\n{stderr}");
    assert_eq!(stdout, "hi local\n");
}

/// A body that **borrows a field** and hands it to a call crosses.
///
/// `&mut self.counter` is a borrow of a *projected* place — through the `&mut self`
/// dereference and into one field — and it is the one borrow a body cannot fold into
/// the call it serves, because the field is not the receiver itself. `MetaTy::Ref`
/// cannot spell a reference to a field, so the place is the record. Before
/// `BUSTYBODY5` this body was withheld with "an rvalue of shape borrow", which is the
/// sentence `proc_macro2`'s `TokenStream::extend` was refused on.
#[test]
fn a_borrow_of_a_field_passed_to_a_call_crosses() {
    let dir = scratch("field-borrow");
    let out = dependency(&dir);
    let bodies = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file");
    assert!(bodies.starts_with("BUSTYBODY38\n"), "the file names the format that spells a place: {bodies}");
    assert!(bodies.contains("borrow\t"), "the borrow is a carried statement: {bodies}");
    assert!(bodies.contains("\td.f0\n"), "and its place is one dereference and one field: {bodies}");
    assert!(!bodies.contains("withheld\tMachine::keep_and_bump"), "the body is carried, not withheld: {bodies}");
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let mut machine = dep::Machine::new();\n    machine.keep_and_bump(7u8, 5);\n    machine.keep_and_bump(1u8, 2);\n    println!(\"{}\", machine.value());\n}\n",
    );
    assert_eq!(code, Some(0), "a program using the carried body compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7\n", "5 then 2 added to a field, which only the carried call computes");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A **field read** is a value the body carries: `counter.n` through a borrow is one
/// dereference and one field, and it is what a body that returns a field the library
/// keeps is made of.
#[test]
fn a_field_read_is_a_value_the_body_carries() {
    let dir = scratch("field-read");
    let out = dependency(&dir);
    let bodies = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file");
    assert!(bodies.contains("read\t"), "the read is a carried statement: {bodies}");
    assert!(!bodies.contains("withheld\tcount_of"), "the body is carried, not withheld: {bodies}");
    let (code, stdout, stderr) =
        program(&dir, &out, "fn main() {\n    let c = dep::Counter { n: 41 };\n    println!(\"{}\", dep::count_of(1u8, &c));\n}\n");
    assert_eq!(code, Some(0), "a program using the read crosses:\n{stderr}");
    assert_eq!(stdout, "41\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The dependency every release case below calls: one shape per generic item, so a
/// refusal on one cannot hide another.
const RELEASES: &str = "\
pub fn take_string(s: String) -> u64 { s.len() as u64 }

pub fn drop_end<T>(v: T, s: String) -> u64 {
    let _ = v;
    take_string(s)
}

pub fn drop_one_arm<T>(flag: bool, v: T, s: String) {
    let _ = v;
    if flag {
        drop(s);
    }
}

pub fn drop_both_arms<T>(flag: bool, v: T, s: String) {
    let _ = v;
    if flag {
        drop(s);
    } else {
        drop(s);
    }
}

pub fn moved_on_one_path<T>(flag: bool, v: T, s: String) -> u64 {
    let _ = v;
    if flag {
        return take_string(s);
    }
    drop(s);
    7
}

pub fn returned<T>(v: T, s: String) -> String {
    let _ = v;
    s
}

pub fn vec_beside<T>(v: T, items: Vec<u64>) -> u64 {
    let _ = v;
    let _ = items;
    9
}

pub struct Noisy(pub u64);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!(\"noisy {}\", self.0);
    }
}

pub fn glue_beside<T>(v: T, n: Noisy) -> u64 {
    let _ = v;
    n.0 + 100
}
";

/// One shape, under **both** compilers: the dependency and the program are built by
/// each in turn, and the programs' bytes and exit code must agree. The reference is
/// rustc, so a program this build accepts and answers differently is a red rather
/// than a green.
fn agrees_with_rustc(dep: &str, user: &str, name: &str) {
    let build = |compiler: &std::path::Path, backend: Option<&str>, dir: &PathBuf| {
        let mut command = |args: &[&std::ffi::OsStr]| {
            let mut run = Command::new(compiler);
            if let Some(backend) = backend {
                run.env("BUSTY_BACKEND", backend);
            }
            run.args(args).output().expect("the compiler runs")
        };
        std::fs::create_dir_all(dir).expect("a scratch directory");
        std::fs::write(dir.join("dep.rs"), dep).expect("the dependency");
        let out = command(&[
            "--crate-name".as_ref(),
            "dep".as_ref(),
            "--edition=2024".as_ref(),
            "--crate-type".as_ref(),
            "lib".as_ref(),
            "--emit=metadata,link".as_ref(),
            "--out-dir".as_ref(),
            dir.as_os_str(),
            dir.join("dep.rs").as_os_str(),
        ]);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{name}: the dependency did not build under {}:\n{stderr}", compiler.display());
        std::fs::write(dir.join("app.rs"), user).expect("the program");
        let built = command(&[
            "--crate-name".as_ref(),
            "app".as_ref(),
            "--edition=2024".as_ref(),
            "--out-dir".as_ref(),
            dir.as_os_str(),
            "-o".as_ref(),
            dir.join("app").as_os_str(),
            "-L".as_ref(),
            format!("dependency={}", dir.display()).as_ref(),
            "--extern".as_ref(),
            format!("dep={}", dir.join("libdep.rlib").display()).as_ref(),
            dir.join("app.rs").as_os_str(),
        ]);
        let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
        assert!(built.status.success(), "{name}: `{}` refused the program:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("app")).output().expect("the program runs");
        let first = String::from_utf8_lossy(&ran.stderr).lines().next().unwrap_or_default().to_owned();
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code(), first)
    };
    let theirs = build(&rustc(), None, &scratch(&format!("{name}-rustc")));
    assert_eq!(theirs.1, Some(0), "{name}: rustc's own program does not run: {:?}", theirs.2);
    let ours = build(&bustc(), None, &scratch(&format!("{name}-native")));
    assert_eq!(ours, theirs, "{name}: this build's bytes differ from rustc's");
    // The second encoder, when this build carries it: the in-process assembler is
    // where a drop flag is a place and a codegen fact, and a body whose release is
    // wrong reads differently there rather than merely leaking.
    if in_process_available() {
        let arm = build(&bustc(), Some("llvm"), &scratch(&format!("{name}-in-process")));
        assert_eq!(arm, theirs, "{name}: the in-process backend's bytes differ from rustc's");
    }
}

/// Whether this `bustc` carries the in-process assembler, which is a feature build
/// against LLVM 23. A build without it answers `assembler=child`, and asking the
/// child to assemble is not the same arm — so the case says so and runs the one it
/// has rather than pretending.
fn in_process_available() -> bool {
    let out = Command::new(bustc())
        .args(["--print", "busty-backend"])
        .env("BUSTY_BACKEND", "llvm")
        .output()
        .expect("bustc runs");
    String::from_utf8_lossy(&out.stdout).contains("assembler=in-process")
}

/// The file a case's dependency wrote, for the assertions about the records a body
/// crosses as.
fn side_file(name: &str) -> String {
    let dir = scratch(&format!("{name}-side"));
    let out = dependency_of(&dir, RELEASES);
    std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side body file")
}

/// A body that **ends owning** a `String` is carried: the release is a statement the
/// body wrote, the flag that guards it is a local, and the frame's unwind row names
/// both. This is the wall `quote` stood behind — a body with a drop flag was refused
/// with "a body with a drop flag or a release cursor".
#[test]
fn a_body_that_drops_a_string_at_the_end_crosses() {
    let bodies = side_file("release-end");
    assert!(bodies.contains("body\tdrop_end\t2\tu64"), "the body is carried, not withheld: {bodies}");
    assert!(bodies.contains("\nrelease\t1\t3\t-\n"), "the local, its flag and no cursor: {bodies}");
    assert!(bodies.contains("\ndrop\t1\t-\t6\n"), "and the release itself, from a cursor: {bodies}");
    assert!(!bodies.contains("withheld\tdrop_end"), "nothing is withheld: {bodies}");
    agrees_with_rustc(RELEASES, "fn main() {\n    println!(\"{}\", dep::drop_end(1u8, String::from(\"hello\")));\n}\n", "release-end");
}

/// A value dropped inside **one arm** and not the other: the flag is what makes the
/// two paths' releases meet, and the arm that never built the temporary is why the
/// question is "could this frame still hold it" rather than "did every path give it
/// away".
#[test]
fn a_value_dropped_inside_one_arm_crosses() {
    let bodies = side_file("release-one-arm");
    assert!(bodies.contains("body\tdrop_one_arm\t3\t()"), "the body is carried, not withheld: {bodies}");
    assert!(bodies.contains("switch\t4\t4\t5"), "and the exit is guarded by the flag: {bodies}");
    agrees_with_rustc(
        RELEASES,
        "fn main() {\n    dep::drop_one_arm(true, 1u8, String::from(\"taken\"));\n    dep::drop_one_arm(false, 1u8, String::from(\"untaken\"));\n    println!(\"one-arm\");\n}\n",
        "release-one-arm",
    );
}

/// The same value dropped on **both** arms. The two cases are separate files because
/// a body that released on one path and a body that released on both are different
/// answers to the same question, and a fix that closed one and not the other would be
/// two mechanisms wearing one sentence.
#[test]
fn a_value_dropped_on_both_arms_crosses() {
    let bodies = side_file("release-both-arms");
    assert!(bodies.contains("body\tdrop_both_arms\t3\t()"), "the body is carried, not withheld: {bodies}");
    assert!(!bodies.contains("withheld\tdrop_both_arms"), "nothing is withheld: {bodies}");
    agrees_with_rustc(
        RELEASES,
        "fn main() {\n    dep::drop_both_arms(true, 1u8, String::from(\"left\"));\n    dep::drop_both_arms(false, 1u8, String::from(\"right\"));\n    println!(\"both-arms\");\n}\n",
        "release-both-arms",
    );
}

/// **Moved out on one path and dropped on the other**: the third case, and the one
/// the release has to be able to tell from the other two. The flag is set where the
/// value is built and cleared where it is given away, so the frame that returns the
/// call's answer does not free what the callee already owns.
#[test]
fn a_value_moved_on_one_path_and_dropped_on_the_other_crosses() {
    let bodies = side_file("release-moved");
    assert!(bodies.contains("body\tmoved_on_one_path\t3\tu64"), "the body is carried: {bodies}");
    assert!(bodies.contains("\nmove\t"), "the move that gives the value away is a record: {bodies}");
    agrees_with_rustc(
        RELEASES,
        "fn main() {\n    println!(\"{}\", dep::moved_on_one_path(true, 1u8, String::from(\"given\")));\n    println!(\"{}\", dep::moved_on_one_path(false, 1u8, String::from(\"dropped\")));\n}\n",
        "release-moved",
    );
}

/// The control beside the four above: a local **returned** is the exemption that was
/// already there, and it must still be the value that leaves rather than one the
/// frame frees on the way out.
#[test]
fn a_local_that_is_returned_still_leaves() {
    agrees_with_rustc(
        RELEASES,
        "fn main() {\n    println!(\"{}\", dep::returned(1u8, String::from(\"back\")));\n}\n",
        "release-returned",
    );
}

/// A `Vec` beside the `String`: the same release with a **cursor**, which is the
/// local an interrupted release resumes at.
#[test]
fn a_buffer_release_carries_its_cursor() {
    let bodies = side_file("release-vec");
    assert!(bodies.contains("body\tvec_beside\t2\tu64"), "the body is carried: {bodies}");
    assert!(bodies.contains("\nrelease\t1\t3\t4\n"), "the local, its flag and its cursor: {bodies}");
    agrees_with_rustc(RELEASES, "fn main() {\n    println!(\"{}\", dep::vec_beside(1u8, vec![1u64, 2, 3]));\n}\n", "release-vec");
}

/// A type with its own **destructor** beside the `String`: `drop` is the other
/// statement a release is made of, and the bytes the program prints are what prove the
/// glue ran — a release that freed the storage without running it prints nothing.
#[test]
fn a_value_with_glue_is_released_through_it() {
    let bodies = side_file("release-glue");
    assert!(bodies.contains("body\tglue_beside\t2\tu64"), "the body is carried: {bodies}");
    assert!(bodies.contains("\ndrop\t1\t-\t-\n"), "the release is one place's glue: {bodies}");
    agrees_with_rustc(
        RELEASES,
        "fn main() {\n    println!(\"{}\", dep::glue_beside(1u8, dep::Noisy(7)));\n    println!(\"end\");\n}\n",
        "release-glue",
    );
}

/// One type may implement one trait at **several arguments**, and each `impl` writes
/// its own `fn extend`. Filed under `<Self>::<name>` alone they are one key, and a
/// dependent that asks for one impl got whichever the writer walked first — the
/// wrong *reason* while neither carries, and the wrong **body** the moment two do.
/// The key is the path **and the item's own symbol**, which is unique per def by
/// construction and already in every `fn`/`method`/`trait-method` record, so the
/// writer and the reader build it from what they each already hold.
///
/// The instrument here is the side file itself: a dependent cannot reach these two
/// bodies yet — the call site cannot tell `Extend<&u64>` from `Extend<&u8>` for a
/// slice argument, which is its own wall — so what is asserted is the *table*, and
/// that each row still carries the statement its own impl wrote.
#[test]
fn two_impls_of_one_trait_file_two_body_rows() {
    let dir = scratch("two-impls");
    let out = dependency_of(
        &dir,
        "\
pub struct Held { pub n: u64 }

impl Held {
    pub fn bump(&mut self, k: u64) { self.n = self.n + k; }
}

impl core::iter::Extend<&u64> for Held {
    fn extend<'a, I: IntoIterator<Item = &'a u64>>(&mut self, it: I) { let _ = it; self.bump(1); }
}

impl core::iter::Extend<&u8> for Held {
    fn extend<'a, I: IntoIterator<Item = &'a u8>>(&mut self, it: I) { let _ = it; self.bump(10); }
}
",
    );
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    let rows: Vec<&str> = text.lines().filter(|line| line.starts_with("body\tHeld::extend#")).collect();
    assert_eq!(rows.len(), 2, "each impl's body is a row of its own, not one shared key: {text}");
    let keys: Vec<&str> = rows.iter().map(|row| row.split('\t').nth(1).expect("a key")).collect();
    assert_ne!(keys[0], keys[1], "and the two keys differ: {keys:?}");
    assert!(keys.iter().all(|key| key.starts_with("Held::extend#busty_dep_")), "the key is the path plus the item's symbol: {keys:?}");
    // Each row still carries what its own impl wrote, so a key that resolved to the
    // other impl's body would be visible in the bytes.
    assert!(text.contains("i1:u64"), "the `Extend<&u64>` impl's own statement: {text}");
    assert!(text.contains("i10:u64"), "and the `Extend<&u8>` impl's: {text}");
}

/// A dependency's generic free function whose body uses an operator on a type
/// parameter must carry that operator through its bound call; at u32 it runs as
/// the primitive add.
#[test]
fn a_dependency_generic_functions_bound_operator_runs() {
    let dir = scratch("generic-bound-op");
    let out = dependency_of(
        &dir,
        "\
pub fn twice<T: core::ops::Add<Output = T> + Copy>(x: T) -> T { x + x }
pub fn twice_clone<T: Clone>(x: T) -> (T, T) { (x.clone(), x) }
",
    );
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let (a, b) = dep::twice_clone::<u32>(21);\n    println!(\"{} {}\", dep::twice::<u32>(21), a + b);\n}\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "42 42\n", "which is what rustc prints for it");
}

/// A carried generic method that clones a field through a reference must load
/// the field, not copy the reference word into the scalar result.
#[test]
fn a_carried_clone_of_a_generic_field_reads_the_value() {
    let dir = scratch("generic-clone-field");
    let out = dependency_of(
        &dir,
        "\
pub struct Boxed<T> { pub v: T }
impl<T: Clone> Boxed<T> { pub fn dup(&self) -> T { self.v.clone() } }
",
    );
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let b = dep::Boxed { v: 5u32 };\n    println!(\"{}\", b.dup());\n}\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "5\n", "which is what rustc prints for it");
}

/// A generic method whose body borrows an `Option<Box<T>>`: both the boxed
/// local spelling and the `Option::as_ref` rvalue cross in the side body file,
/// so the instantiation reads the same predicate the dependency wrote.
#[test]
fn a_carried_body_reads_an_option_of_a_boxed_parameter() {
    let dir = scratch("option-boxed-param");
    let out = dependency_of(
        &dir,
        "\
pub struct Holder<T> {
    pub last: Option<Box<T>>,
}

impl<T> Holder<T> {
    pub fn has_last(&self) -> bool {
        let held = self.last.as_ref();
        held.is_some()
    }
}
",
    );
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let empty: dep::Holder<u32> = dep::Holder { last: None };\n    let some: dep::Holder<u32> = dep::Holder { last: Some(Box::new(7u32)) };\n    println!(\"{} {}\", empty.has_last(), some.has_last());\n}\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "false true\n", "which is what rustc prints for it");
}

/// A generic `Iterator` impl whose `next` forwards through a trait object: the
/// call is a vtable slot, so the carried body records `vtablecall` and the
/// generic parameter's `Option<&T>` return settles through the unified reference
/// spelling.
#[test]
fn a_generic_iterator_carries_its_vtable_call() {
    let dir = scratch("vtable-call");
    let out = dependency_of(
        &dir,
        "\
use core::ops::Deref;
trait Walk<'a, T: 'a>: Iterator<Item = &'a T> {}
struct NoDrop<T: ?Sized>(core::mem::ManuallyDrop<T>);
impl<T: ?Sized> Deref for NoDrop<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
pub struct Iter<'a, T: 'a> {
    inner: Box<NoDrop<dyn Walk<'a, T> + 'a>>,
}
impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }
}
",
    );
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.contains("body\tIter<param:0>::next#"), "the generic iterator body is carried: {text}");
    assert!(text.contains("\tvtable:0:0:next\t"), "its trait-object call is a vtable slot: {text}");
}

/// A method from a dependency takes an `impl FnMut(..) -> Result<..>` argument:
/// the protocol carries the callable bound so a closure written at the call site
/// is checked against the parameter's own type and its fields resolve.
#[test]
fn a_dependency_method_types_its_closure_argument() {
    let dir = scratch("method-closure-param");
    let out = dependency_of(
        &dir,
        "\
pub struct A { pub x: u32 }
pub struct Meta { pub path: u32 }
pub struct E;
impl A {
    pub fn parse_nested_meta(&self, logic: impl FnMut(Meta) -> Result<(), E>) -> u32 {
        let _ = logic;
        1
    }
}
",
    );
    let (code, stdout, stderr) = program(
        &dir,
        &out,
        "fn main() {\n    let a = dep::A { x: 0 };\n    let r = a.parse_nested_meta(|m| {\n        println!(\"path={}\", m.path);\n        Ok(())\n    });\n    println!(\"r={}\", r);\n}\n",
    );
    assert_eq!(code, Some(0), "the program builds and runs:\n{stderr}");
    assert_eq!(stdout, "r=1\n", "which is what rustc prints for it");
}

/// A generic body that calls an associated function on an associated type:
/// `T::Token::peek()` resolves through the bound `Peek::Token: Token` even when
/// `Token` has a blanket impl requiring another bound.
#[test]
fn a_carried_body_calls_a_function_on_an_associated_type_bound() {
    let dir = scratch("assoc-type-bound-fn");
    let out = dependency_of(
        &dir,
        "\
pub trait Token { fn peek() -> bool; }
pub trait CustomToken { fn peek() -> bool; }
impl<T: CustomToken> Token for T { fn peek() -> bool { T::peek() } }
pub trait Peek { type Token: Token; }
pub struct Buffer;
impl Buffer {
    pub fn peek<T: Peek>(&self) -> bool {
        T::Token::peek()
    }
}
",
    );
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.contains("body\tBuffer::peek#"), "the generic body is carried: {text}");
    assert!(text.contains("\ntraitassoc\t"), "the associated function is a bound call: {text}");
}
