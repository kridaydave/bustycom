//! `b.as_ref()` through rustc's `impl<T: ?Sized> AsRef<T> for Box<T>`.
//!
//! The receiver may stand behind references and, for an owning trait object, be
//! the one-word pointer to an object's two words: `clap_builder`'s
//! `ValueParserInner::Other(o) => o.as_ref()` borrows a `Box<dyn AnyValueParser>`
//! and used to report `no method named as_ref found for dyn AnyValueParser`.
//!
//! The view is the pointee the box owns, borrowed rather than copied: a
//! `Box<str>` and a `Box<[T]>` hold their pair inline, and the owning object's
//! pair is stepped through once. The values the view reads back are what pins
//! each shape — a length zeroed or a pointer off by a word still compiles.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-box-as-ref-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` as a program and run it, answering the build's stderr and the
/// program's stdout.
fn run(source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{name}: this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (stderr, stdout)
}

/// The clap shape: a match over a borrowed enum whose arm binds the boxed
/// object, and `o.as_ref()` hands back `&dyn Trait` with no expected type in the
/// arm to name the target. A `&Box<dyn Trait>` parameter is the same view one
/// reference out.
#[test]
fn a_boxed_trait_object_borrows_the_object_it_owns() {
    let (_, stdout) = run(
        r#"
trait Talk { fn say(&self) -> u32; }
struct Hi;
impl Talk for Hi { fn say(&self) -> u32 { 7 } }
enum E { Other(Box<dyn Talk>) }
struct H(E);
impl H {
    fn get(&self) -> &dyn Talk {
        match &self.0 { E::Other(o) => o.as_ref() }
    }
}
fn get_ref(b: &Box<dyn Talk>) -> &dyn Talk { b.as_ref() }
fn main() {
    let h = H(E::Other(Box::new(Hi)));
    let r: &dyn Talk = h.get();
    let b: Box<dyn Talk> = Box::new(Hi);
    let q: &dyn Talk = get_ref(&b);
    println!("{} {}", r.say(), q.say());
}
"#,
        "dyn",
    );
    assert_eq!(stdout.trim(), "7 7");
}

/// A `Box<T>` and a `&Box<T>` both view the pointee the box owns.
#[test]
fn a_box_and_a_reference_to_it_view_the_pointee() {
    let (_, stdout) = run(
        r#"
struct S { v: u32 }
fn get(b: &Box<S>) -> &S { b.as_ref() }
fn main() {
    let b: Box<S> = Box::new(S { v: 41 });
    let r: &S = b.as_ref();
    let q: &S = get(&b);
    println!("{} {}", r.v, q.v);
}
"#,
        "struct",
    );
    assert_eq!(stdout.trim(), "41 41");
}

/// The inline-pair pointees: `Box<str>` and `Box<[T]>` answer the text and the
/// slice they hold, and a `Box<String>` answers the string.
#[test]
fn boxed_text_and_slices_answer_their_own_pair() {
    let (_, stdout) = run(
        r#"
fn main() {
    let bs: Box<str> = Box::from("hey");
    let rs: &str = bs.as_ref();
    let bv: Box<[u8]> = Box::from(&[1u8, 2][..]);
    let rv: &[u8] = bv.as_ref();
    let bstr: Box<String> = Box::new(String::from("ok"));
    let q: &String = bstr.as_ref();
    println!("{} {} {} {}", rs, rv.len(), rv[1], q);
}
"#,
        "inline",
    );
    assert_eq!(stdout.trim(), "hey 2 2 ok");
}
