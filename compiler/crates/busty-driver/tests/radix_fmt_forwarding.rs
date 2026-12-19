//! A `{:x}` over a type whose own `LowerHex` writes the digits.
//!
//! `quote`'s `IdentFragmentAdapter<T: IdentFragment>` carries four forwarding
//! impls — `impl<T: IdentFragment + LowerHex> LowerHex for IdentFragmentAdapter<T>`
//! — beside its `Display`, because `format_ident!` may be handed a radix. The
//! traits exist (the floor splices them for a crate that names one) and the
//! integer rows behind them print the digits, but a placeholder's type character
//! dispatch asked only for `Display` or `Debug`: `{:x}` of a wrapper was
//! "`W` doesn't implement `Display`", and `{:x}` of an integer was the only radix
//! this build could print at all.
//!
//! The parts are now read from the trait the type character names, so a radix
//! over a wrapper is the same ordinary call to the type's own `fmt` a `{:?}`
//! over a derived `Debug` already was. Two flags ride beside it rather than
//! through it: `#` is the sink's (the body reads `alternate()`, as rustc's body
//! does), and a width or precision is refused by name, because rustc pads
//! *through* that body and this build cannot carry a spec into an impl.
//!
//! The dependency is where the forwarding is written, so the rows these tests
//! read cross a crate boundary the way `quote`'s do.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> PathBuf {
    std::env::var_os("RUSTC_REAL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("rustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-radix-fmt-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build_dep(compiler: &Path, dir: &Path, src: &str) -> (bool, String) {
    let file = dir.join("dep.rs");
    std::fs::write(&file, src).expect("the dependency");
    let out = Command::new(compiler)
        .args(["--edition=2021", "--crate-name", "dep", "--crate-type", "lib", "--emit=metadata,link"])
        .arg("-o")
        .arg(dir.join("libdep.rlib"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn build_user(compiler: &Path, dir: &Path, src: &str) -> std::process::Output {
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    Command::new(compiler)
        .args(["--edition=2021", "--extern"])
        .arg(format!("dep={}", dir.join("libdep.rlib").display()))
        .arg("-L")
        .arg(dir)
        .arg("-o")
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs")
}

/// The dependent's stdout and exit code under both compilers, which must agree.
fn agrees_with_rustc(dep: &str, user: &str, name: &str) {
    let build = |compiler: &Path, dir: &Path| {
        let (ok, stderr) = build_dep(compiler, dir, dep);
        assert!(ok, "{name}: the dependency did not build:\n{stderr}");
        let out = build_user(compiler, dir, user);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{name}: `{}` refused the dependent:\n{stderr}", compiler.display());
        let ran = Command::new(dir.join("probe")).output().expect("the program runs");
        (String::from_utf8_lossy(&ran.stdout).into_owned(), ran.status.code())
    };
    let theirs = build(&rustc(), &scratch(&format!("{name}-rustc")));
    let dir = scratch(name);
    let ours = build(&bustc(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ours.0, theirs.0, "{name}: this build's bytes differ from rustc's");
    assert_eq!(ours.1, theirs.1, "{name}: exit codes differ");
}

/// Compile one program and answer this compiler's stderr.
fn stderr_of(src: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("probe.rs");
    std::fs::write(&file, src).expect("the program");
    let out = Command::new(bustc())
        .args(["--edition=2021", "-o"])
        .arg(dir.join("probe"))
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const DEP: &str = r#"
use std::fmt::{self, Binary, Formatter, LowerHex, Octal, Result, UpperHex};

/// A newtype whose four radix rows all forward to the integer it holds, which is
/// `quote`'s `IdentFragmentAdapter` with the bound already settled.
pub struct P(pub u8);

impl LowerHex for P {
    fn fmt(&self, f: &mut Formatter) -> Result { LowerHex::fmt(&self.0, f) }
}
impl UpperHex for P {
    fn fmt(&self, f: &mut Formatter) -> Result { UpperHex::fmt(&self.0, f) }
}
impl Octal for P {
    fn fmt(&self, f: &mut Formatter) -> Result { Octal::fmt(&self.0, f) }
}
impl Binary for P {
    fn fmt(&self, f: &mut Formatter) -> Result { Binary::fmt(&self.0, f) }
}
"#;

/// Every integer width's digits, the alternate form's prefix, and the same four
/// through a wrapper over a type parameter — twice nested, and reached from a
/// generic function whose bound is the trait the placeholder names.
#[test]
fn a_wrappers_radix_impls_print_rustcs_bytes() {
    agrees_with_rustc(
        DEP,
        r#"
use dep::P;

struct W<T>(T);

impl<T: std::fmt::LowerHex> std::fmt::LowerHex for W<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::LowerHex::fmt(&self.0, f) }
}
impl<T: std::fmt::UpperHex> std::fmt::UpperHex for W<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::UpperHex::fmt(&self.0, f) }
}
impl<T: std::fmt::Octal> std::fmt::Octal for W<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::Octal::fmt(&self.0, f) }
}
impl<T: std::fmt::Binary> std::fmt::Binary for W<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::Binary::fmt(&self.0, f) }
}

fn show<T: std::fmt::LowerHex + std::fmt::UpperHex + std::fmt::Octal + std::fmt::Binary>(t: T) -> String {
    format!("{:x} {:X} {:o} {:b} {:#x} {:#X} {:#o} {:#b}", t, t, t, t, t, t, t, t)
}

fn main() {
    println!("{:x} {:X} {:o} {:b}", 255u8, 255u8, 255u8, 255u8);
    println!("{:#x} {:#X} {:#o} {:#b}", 255u8, 255u8, 255u8, 255u8);
    println!("{:x} {:X} {:o} {:b}", 127i8, 65535u16, 255i32, 255u64);
    println!("{:#x} {:x} {:o} {:b}", 0u8, -1i8, -1i8, -1i32);
    println!("{:x} {:X} {:o} {:b}", P(255), P(255), P(255), P(255));
    println!("{:#x} {:#X} {:#o} {:#b}", P(255), P(255), P(255), P(255));
    println!("{:x} {:#x} {:o} {:b}", P(0), P(0), P(255), P(255));
    println!("{:x} {:X} {:o} {:b}", W(P(255)), W(P(255)), W(P(255)), W(P(255)));
    println!("{:#x} {:#o}", W(P(255)), W(P(255)));
    println!("{}", show(W(P(200))));
    println!("{:x}", W(W(P(9))));
}
"#,
        "wrapper",
    );
}

/// `{:x}` of a type with no radix impl is rustc's `E0277`, naming the trait the
/// type character asked for rather than `Display`, which the program never wrote.
#[test]
fn a_radix_placeholder_names_the_trait_the_type_lacks() {
    let stderr = stderr_of(
        r#"
struct S(u8);

fn main() {
    println!("{:x}", S(1));
}
"#,
        "missing",
    );
    assert!(
        stderr.contains("error[E0277]: the trait bound `S: LowerHex` is not satisfied"),
        "the refusal does not name `LowerHex`:\n{stderr}"
    );
    assert!(!stderr.contains("impl Display"), "the refusal named `Display` for a `{{:x}}`:\n{stderr}");
}

/// A width on a type's own radix impl is still refused — rustc pads through that
/// body and this build cannot carry a spec into one — and the sentence names the
/// trait the placeholder wrote. The `Display`/`Debug` spelling it replaced is
/// gone: a `{:5x}` that named `Display` sent a reader to check a rendering the
/// program does not have.
#[test]
fn a_width_on_a_types_own_radix_impl_names_that_trait() {
    let radix = stderr_of(
        r#"
struct W(u8);

impl std::fmt::LowerHex for W {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::LowerHex::fmt(&self.0, f) }
}

fn main() {
    println!("{:5x}", W(1));
}
"#,
        "width-radix",
    );
    assert!(
        radix.contains("a width or precision on a type's own `LowerHex` impl"),
        "the refusal does not name `LowerHex`:\n{radix}"
    );
    assert!(!radix.contains("`Display`/`Debug` impl"), "the old sentence is still reachable:\n{radix}");

    let display = stderr_of(
        r#"
struct W(u8);

impl std::fmt::Display for W {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::Display::fmt(&self.0, f) }
}

fn main() {
    println!("{:5}", W(1));
}
"#,
        "width-display",
    );
    assert!(display.contains("a width or precision on a type's own `Display` impl"), "{}", display);
    assert!(!display.contains("`Display`/`Debug` impl"), "{}", display);
}

/// `{:x}` of a dependency's type, in a dependent whose own text never names a
/// radix trait.
///
/// The floor writes `Octal`/`LowerHex`/`UpperHex`/`Binary` into `core::fmt` only
/// for a crate whose words name one (`prelude::names_radix`), because `{:x}` of
/// an integer is a leaf that prints its own digits. This dependent names none of
/// them — the placeholder is the whole of its demand — so the only def of
/// `LowerHex` in its resolution is the one the image's `impl LowerHex for P`
/// materialised on the way in, and the only answer is the `trait-method` row
/// beside it. Reading the placeholder's trait off the splice alone refused
/// `the trait bound `P: LowerHex` is not satisfied` while the image carried both
/// records.
#[test]
fn a_dependents_radix_reaches_the_impl_the_image_carried() {
    agrees_with_rustc(
        DEP,
        r#"
use dep::P;

fn main() {
    println!("{:x}", P(255));
    println!("{:#x}", P(0));
    println!("{:X}", P(171));
}
"#,
        "carried-radix",
    );
}

/// The carried row answers for the type it was written for and for no other: a
/// dependent that asks the same placeholder of a type the image left out is
/// rustc's `E0277`, in the sentence rustc writes.
#[test]
fn a_carried_radix_row_does_not_answer_for_a_type_without_one() {
    const DEP_WITHOUT_Q: &str = r#"
pub struct P(pub u8);
pub struct Q(pub u8);

impl std::fmt::LowerHex for P {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { std::fmt::LowerHex::fmt(&self.0, f) }
}
"#;
    let dir = scratch("carried-radix-missing");
    let (built, stderr) = build_dep(&bustc(), &dir, DEP_WITHOUT_Q);
    assert!(built, "the dependency did not build:\n{stderr}");
    let out = build_user(&bustc(), &dir, "fn main() { println!(\"{:x}\", dep::Q(1u8)); }");
    let _ = std::fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "the dependent built a `{{:x}}` of a type with no impl:\n{stderr}");
    assert!(
        stderr.contains("error[E0277]: the trait bound `Q: LowerHex` is not satisfied"),
        "the refusal does not name `Q: LowerHex`:\n{stderr}"
    );
}
