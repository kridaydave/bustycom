//! A `Drop` impl with a type parameter of its own.
//!
//! `csv 1.4.0` writes `impl<W: io::Write> Drop for Writer<W>` at `writer.rs:589`,
//! and this build refused it by name — `a generic `Drop` impl` — because its glue
//! called one body per type and the body a generic impl writes does not exist
//! until the type's argument is substituted. rustc accepts the shape, so the
//! refusal was a wall in front of a whole crate; the mechanism it needed is the
//! one the driver already has for a generic function: one body per instantiation.
//!
//! The destructor is the one body nothing calls from a resolved call site — glue
//! names its symbol directly — so the release is what has to reach it. Each case
//! here is compared against rustc's own run, bytes and exit code, because the
//! number a destructor prints is what distinguishes the body that ran from the one
//! that did not.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-generic-drop-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr, exit code)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String, i32) {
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
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let code = ran.status.code().unwrap_or(-1);
    let _ = std::fs::remove_dir_all(&dir);
    (stdout, stderr, code)
}

/// The stdout and exit code both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, stderr, our_code) = build_and_run(&bustc(), source, name);
    let (theirs, _, their_code) = build_and_run(Path::new("rustc"), source, name);
    // The refusal this unit removed: a program rustc builds must not be answered
    // with the sentence at all, whichever stage of the build looked at it.
    assert!(
        !stderr.contains("a generic `Drop` impl"),
        "`{name}` was refused with the sentence this unit removed:\n{stderr}"
    );
    assert_eq!(our_code, their_code, "`{name}` exited differently than under rustc:\n{stderr}");
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// One program's refusal from both compilers: `(ours, theirs)`, with both builds
/// required to fail. The code is rustc's, so the sentence is rustc's too.
fn refused_both_ways(source: &str, name: &str) -> (String, String) {
    let ours = refusal(&bustc(), source, name);
    let theirs = refusal(Path::new("rustc"), source, name);
    (ours, theirs)
}

fn refusal(compiler: &Path, source: &str, name: &str) -> String {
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
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{} accepted a program rustc refuses", compiler.display());
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// `E0367` where the impl asks for a bound the type does not declare — the sharp
/// one, because a value of that type exists and the destructor would run at it.
#[test]
fn a_bound_the_type_does_not_declare_is_a_refusal_at_the_impl() {
    let source = r#"
struct S<T> {
    t: T,
}

impl<T: Clone> Drop for S<T> {
    fn drop(&mut self) {}
}

struct NoClone;

fn main() {
    let _s = S { t: NoClone };
}
"#;
    let (ours, theirs) = refused_both_ways(source, "stray_bound");
    let sentence = "`Drop` impl requires `T: Clone` but the struct it is implemented for does not";
    assert!(theirs.contains("error[E0367]"), "rustc's own code\n{theirs}");
    assert!(ours.contains("error[E0367]"), "the refusal is not rustc's code:\n{ours}");
    assert!(ours.contains(sentence), "the sentence does not name the stray bound:\n{ours}");
    assert!(theirs.contains(sentence), "rustc names a different bound than this test pins:\n{theirs}");
}

/// A *tighter* bound is the same refusal: equality, not a subset.
#[test]
fn a_tighter_bound_is_a_refusal_naming_the_bound_the_type_does_not_declare() {
    let source = r#"
struct S<T: Clone> {
    t: T,
}

impl<T: Clone + Copy> Drop for S<T> {
    fn drop(&mut self) {}
}

fn main() {
    let _s = S { t: 1u8 };
}
"#;
    let (ours, theirs) = refused_both_ways(source, "tighter_bound");
    assert!(theirs.contains("error[E0367]"), "rustc's own code\n{theirs}");
    assert!(
        ours.contains("`Drop` impl requires `T: Copy` but the struct it is implemented for does not"),
        "the tighter bound is the one to name:\n{ours}"
    );
}

/// The other direction: the bound the type declares and the impl left out is the
/// destructor's own unsatisfied obligation, which rustc reports as `E0277`.
#[test]
fn a_bound_the_impl_left_out_is_an_unsatisfied_obligation() {
    let source = r#"
struct S<T: Clone> {
    t: T,
}

impl<T> Drop for S<T> {
    fn drop(&mut self) {}
}

fn main() {
    let _s = S { t: 1u8 };
}
"#;
    let (ours, theirs) = refused_both_ways(source, "weaker_bound");
    assert!(theirs.contains("error[E0277]"), "rustc's own code\n{theirs}");
    assert!(ours.contains("error[E0277]"), "the refusal is not rustc's code:\n{ours}");
    assert!(ours.contains("the trait bound `T: Clone` is not satisfied"), "the sentence rustc writes:\n{ours}");
}

/// An enum's name is the noun in the sentence, as rustc's is.
#[test]
fn an_enum_is_named_as_an_enum() {
    let source = r#"
enum E<T> {
    A(T),
    B,
}

impl<T: Clone> Drop for E<T> {
    fn drop(&mut self) {}
}

fn main() {
    let _e = E::A(1u8);
}
"#;
    let (ours, theirs) = refused_both_ways(source, "enum_bound");
    assert!(theirs.contains("the enum it is implemented for"), "rustc's own words\n{theirs}");
    assert!(ours.contains("`Drop` impl requires `T: Clone` but the enum it is implemented for does not"), "{ours}");
}

/// The rule must not be satisfied by refusing everything. Every spelling a caller
/// writes of a *conforming* impl compiles, and none of them carries the sentence:
/// a bound in a `where` clause on either side, bounds written in a different
/// order, `?Sized`, and an impl that repeats the declaration's bound verbatim.
#[test]
fn a_conforming_impl_is_accepted_at_every_spelling() {
    let cases = [
        (
            "inline",
            r#"
struct S<T: Tag> {
    t: T,
}

impl<T: Tag> Drop for S<T> {
    fn drop(&mut self) {}
}
"#,
        ),
        (
            "where_on_the_impl",
            r#"
struct S<T: Tag> {
    t: T,
}

impl<T> Drop for S<T>
where
    T: Tag,
{
    fn drop(&mut self) {}
}
"#,
        ),
        (
            "where_on_the_type",
            r#"
struct S<T>
where
    T: Tag,
{
    t: T,
}

impl<T: Tag> Drop for S<T> {
    fn drop(&mut self) {}
}
"#,
        ),
        (
            "order_and_two_bounds",
            r#"
struct S<T: Tag + Named> {
    t: T,
}

impl<T: Named + Tag> Drop for S<T> {
    fn drop(&mut self) {}
}
"#,
        ),
        (
            "relaxed_sized",
            r#"
struct S<T: ?Sized + Tag> {
    t: *const T,
}

impl<T: Tag> Drop for S<T> {
    fn drop(&mut self) {}
}
"#,
        ),
    ];
    for (name, body) in cases {
        let source = format!(
            r#"
trait Tag {{
    fn tag(&self) -> i64;
}}

trait Named {{
    fn name(&self) -> i64;
}}

{body}

fn main() {{
    println!("ok");
}}
"#
        );
        let (ours, stderr, our_code) = build_and_run(&bustc(), &source, &format!("conforming_{name}"));
        assert!(
            !stderr.contains("E0367"),
            "`{name}` is a conforming impl and was refused as E0367:\n{stderr}"
        );
        assert_eq!(our_code, 0, "`{name}` did not build:\n{stderr}");
        assert_eq!(ours, "ok\n");
    }
}

/// The bound, the parameter's use in the body, and the two scopes a caller writes:
/// a local dropped at the end of `main`, and one a block drops early.
const WRAPS: &str = r#"
trait Tag {
    fn tag(&self) -> i64;
}

struct One;
impl Tag for One {
    fn tag(&self) -> i64 {
        1
    }
}

struct Nine(u8);
impl Tag for Nine {
    fn tag(&self) -> i64 {
        self.0 as i64
    }
}

struct Wrap<T: Tag> {
    value: T,
    n: u32,
}

impl<T: Tag> Drop for Wrap<T> {
    fn drop(&mut self) {
        println!("drop {} {}", self.value.tag(), self.n);
    }
}
"#;

#[test]
fn a_parameter_read_inside_the_destructor_runs_at_each_instantiation() {
    let source = format!(
        r#"{WRAPS}
fn main() {{
    let held = Wrap {{ value: One, n: 1 }};
    println!("held {{}}", held.n);
    {{
        let block = Wrap {{ value: Nine(4), n: 2 }};
        println!("block {{}}", block.n);
    }}
    let last = Wrap {{ value: Nine(7), n: 3 }};
    println!("last {{}}", last.n);
}}
"#
    );
    // The block's value prints its own destructor before `last` exists, and the
    // two locals go in reverse declaration order at the end of `main`.
    let out = same_as_rustc(&source, "scopes");
    assert_eq!(out, "held 1\nblock 2\ndrop 4 2\nlast 3\ndrop 7 3\ndrop 1 1\n");
}

/// The shape csv writes: the destructor calls the type's own method, which is a
/// second generic body the release reaches through the destructor.
#[test]
fn the_destructor_calls_a_generic_method_of_its_own_type() {
    let source = format!(
        r#"{WRAPS}
struct Chan<T: Tag> {{
    value: T,
    out: Vec<u8>,
}}

impl<T: Tag> Chan<T> {{
    fn flush(&mut self) -> usize {{
        self.out.push(self.value.tag() as u8);
        self.out.len()
    }}
}}

impl<T: Tag> Drop for Chan<T> {{
    fn drop(&mut self) {{
        let n = self.flush();
        println!("drop {{}} {{}} {{}}", self.value.tag(), self.out.len(), n);
    }}
}}

fn main() {{
    let mut a = Chan {{ value: One, out: Vec::new() }};
    println!("a {{}}", a.flush());
    let b = Chan {{ value: Nine(6), out: Vec::new() }};
    drop(b);
    println!("after");
}}
"#
    );
    let out = same_as_rustc(&source, "chan");
    // `a` is flushed by the call and then by its destructor, which is why the
    // buffer's length is two when it goes; `b` is released at the `drop` call.
    assert_eq!(out, "a 1\ndrop 6 1 1\nafter\ndrop 1 2 2\n");
}

/// The type is only reached through another generic type: `Pair<T>` holds a
/// `Wrap<T>`, so the release that runs the destructor is the *field*'s glue one
/// level down, and a vector of them reaches it through an element walk.
#[test]
fn a_generic_type_reaches_the_destructor_through_a_field_and_a_vector() {
    let source = format!(
        r#"{WRAPS}
struct Pair<T: Tag> {{
    inner: Wrap<T>,
    tag: u8,
}}

fn main() {{
    let pair = Pair {{ inner: Wrap {{ value: Nine(2), n: 3 }}, tag: 5 }};
    println!("pair {{}}", pair.tag);
    let items = vec![Wrap {{ value: Nine(8), n: 8 }}, Wrap {{ value: Nine(9), n: 9 }}];
    println!("items {{}}", items.len());
}}
"#
    );
    let out = same_as_rustc(&source, "nested");
    assert_eq!(out, "pair 5\nitems 2\ndrop 8 8\ndrop 9 9\ndrop 2 3\n");
}

/// A `Drop` impl whose parameter is bound and whose body writes through `&mut
/// self`: the field the destructor changes is the one it prints, so a body run
/// on a copy would print the value before the write.
#[test]
fn the_destructor_writes_through_the_receiver_it_is_given() {
    let source = format!(
        "{WRAPS}{}",
        r#"
struct Ninth<T: Tag> {
    value: T,
    n: u32,
}

impl<T: Tag> Drop for Ninth<T> {
    fn drop(&mut self) {
        self.n = self.n + 100;
        println!("drop {} {}", self.value.tag(), self.n);
    }
}

fn main() {
    let one = Ninth { value: Nine(1), n: 1 };
    println!("one {}", one.n);
}
"#
    );
    let (ours, stderr, our_code) = build_and_run(&bustc(), &source, "receiver");
    let (theirs, _, their_code) = build_and_run(Path::new("rustc"), &source, "receiver");
    assert!(!stderr.contains("a generic `Drop` impl"), "the removed refusal is reachable:\n{stderr}");
    assert_eq!(our_code, their_code, "`receiver` exited differently than under rustc:\n{stderr}");
    assert_eq!(ours, theirs, "`receiver` printed differently than under rustc");
    assert_eq!(ours, "one 1\ndrop 1 101\n");
}
