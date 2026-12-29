//! A generic impl keyed on a container crosses a crate boundary: `quote`'s
//! `impl<T: ToTokens> ToTokens for Option<T>` is what makes a dependent's
//! `Option<X>: ToTokens` answerable and its method callable.
//!
//! The dependency carries the impl header with its parameter's bounds, a method
//! row naming the self type as `Option<param:0>`, and the method's body in the
//! side file. The dependent checks the instantiated bound against its own impl
//! and emits the method body at the concrete argument.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-generic-impl-{}-{name}-{nanos}", std::process::id()));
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

const DEP: &str = "\
pub trait Toks {
    fn emit(&self) -> u64;
}

impl<T: Toks> Toks for Option<T> {
    fn emit(&self) -> u64 {
        if let Some(t) = self {
            t.emit()
        } else {
            0
        }
    }
}
";

fn dependency(dir: &PathBuf, source: &str) -> PathBuf {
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

/// The image carries the impl header and the method row, and the side file
/// carries the method's body instead of withholding it.
#[test]
fn a_generic_container_impl_crosses_in_the_image_and_the_body_file() {
    let dir = scratch("image");
    let out = dependency(&dir, DEP);
    let meta = std::fs::read(out.join("libdep.rmeta")).expect("the image");
    let meta = String::from_utf8_lossy(&meta);
    assert!(
        meta.lines().any(|line| line.starts_with("generic-impl\tToks\tOption<param:0>\t")),
        "the impl header crosses:\n{meta}"
    );
    assert!(
        meta.lines().any(|line| {
            line.starts_with("generic-trait-method\t") && line.contains("\tToks\tOption<param:0>\temit\t")
        }),
        "the method row crosses:\n{meta}"
    );
    let bodies = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(
        bodies.lines().any(|line| line.starts_with("body\tOption<param:0>::emit#")),
        "the method's body crossed: {bodies}"
    );
    assert!(
        !bodies.lines().any(|line| line.starts_with("withheld\tOption<param:0>::emit#")),
        "and is not withheld: {bodies}"
    );
}

/// The dependent instantiates the carried impl method at its own implementing
/// type, and the program prints rustc's answer.
#[test]
fn a_program_calls_a_carried_generic_impl_method() {
    let dir = scratch("runs");
    let out = dependency(&dir, DEP);
    let app = "\
use dep::Toks;

struct Key(u64);

impl Toks for Key {
    fn emit(&self) -> u64 {
        self.0
    }
}

fn main() {
    let some: Option<Key> = Some(Key(7));
    let none: Option<Key> = None;
    println!(\"{} {}\", some.emit(), none.emit());
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7 0\n", "the carried impl method ran at the dependent's type");
}

/// `impl<T: ?Sized + ToTokens> ToTokens for Box<T>`: a generic impl keyed on a
/// boxed parameter, whose method body re-dispatches through the bound.
const BOX_DEP: &str = "\
pub trait Tok {
    fn go(&self) -> u64;
}

impl<X: Tok + ?Sized> Tok for Box<X> {
    fn go(&self) -> u64 {
        (**self).go()
    }
}
";

#[test]
fn a_generic_box_impl_crosses_and_runs() {
    let dir = scratch("box");
    let out = dependency(&dir, BOX_DEP);
    let meta = std::fs::read(out.join("libdep.rmeta")).expect("the image");
    let meta = String::from_utf8_lossy(&meta);
    assert!(
        meta.lines().any(|line| line.starts_with("generic-impl\tTok\tBox<param:0>\t")),
        "the boxed impl header crosses:\n{meta}"
    );
    let app = "\
use dep::Tok;

struct Key(u64);

impl Tok for Key {
    fn go(&self) -> u64 {
        self.0
    }
}

fn main() {
    let b: Box<Key> = Box::new(Key(7));
    println!(\"{}\", b.go());
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7\n", "the carried boxed impl dispatched through its bound");
}

/// `impl<T: ?Sized + ToTokens> ToTokens for &T`: a generic impl keyed on a
/// reference, whose bound makes `&X: ToTokens` follow from `X`.
const REF_DEP: &str = "\
pub trait Tok {
    fn go(&self) -> u64;
}

impl<X: Tok + ?Sized> Tok for &X {
    fn go(&self) -> u64 {
        (**self).go()
    }
}
";

#[test]
fn a_generic_reference_impl_crosses_and_runs() {
    let dir = scratch("ref");
    let out = dependency(&dir, REF_DEP);
    let meta = std::fs::read(out.join("libdep.rmeta")).expect("the image");
    let meta = String::from_utf8_lossy(&meta);
    assert!(
        meta.lines().any(|line| line.starts_with("generic-impl\tTok\t&param:0\t")),
        "the reference impl header crosses:\n{meta}"
    );
    let app = "\
use dep::Tok;

struct Key(u64);

impl Tok for Key {
    fn go(&self) -> u64 {
        self.0
    }
}

fn main() {
    let k = Key(7);
    let r = &k;
    println!(\"{}\", r.go());
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7\n", "the carried reference impl dispatched through its bound");
}

/// `Option<&Key>` is the niche'd `OptRef` shape: the carried `Option<T>` impl
/// matches it as `T = &Key`, and its body's bound call dispatches to the
/// carried `&T` impl and through its own dereference.
const OPTION_REF_DEP: &str = "\
pub trait Tok {
    fn go(&self) -> u64;
}

impl<X: Tok + ?Sized> Tok for &X {
    fn go(&self) -> u64 {
        (**self).go()
    }
}

impl<X: Tok> Tok for Option<X> {
    fn go(&self) -> u64 {
        match self {
            Some(x) => x.go(),
            None => 99,
        }
    }
}
";

#[test]
fn a_carried_option_impl_runs_on_a_reference_payload() {
    let dir = scratch("option-ref");
    let out = dependency(&dir, OPTION_REF_DEP);
    let app = "\
use dep::Tok;

struct Key(u64);

impl Tok for Key {
    fn go(&self) -> u64 {
        self.0
    }
}

fn main() {
    let k = Key(7);
    let some: Option<&Key> = Some(&k);
    let none: Option<&Key> = None;
    println!(\"{} {}\", some.go(), none.go());
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "7 99\n", "the carried option impl dispatched on a reference payload");
}

/// A generic trait impl whose self type is a plain ADT, not a container over
/// its parameter: `impl<I, T> From<I> for RawArgs` in clap_lex.
#[test]
fn a_generic_target_impl_crosses_and_runs() {
    let dir = scratch("adt");
    let out = dependency(
        &dir,
        "pub struct Pair(pub u64);\n\
         impl<A: Into<u64>, B: Into<u64>> From<(A, B)> for Pair {\n\
         fn from(v: (A, B)) -> Self { Pair(v.0.into() + v.1.into()) }\n\
         }\n\
         pub fn sum(a: u8, b: u8) -> u64 { Pair::from((a, b)).0 }\n",
    );
    let (code, stdout, stderr) = program(&dir, &out, "fn main() { println!(\"{}\", dep::sum(1, 2)); }\n");
    assert_eq!(code, Some(0), "the generic target impl can be called:\n{stderr}");
    assert_eq!(stdout, "3\n");
}
