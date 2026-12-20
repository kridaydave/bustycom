// `X::from(arg)` with more than one `From` impl on `X`: the argument's own type
// picks the impl, before the position is allowed to coerce.
//
// Two halves, and the second is the reason the first exists. A local type with
// `From<A>` and `From<B>` answers by the argument (`clap_builder`'s
// `impl From<OsStr> for std::path::PathBuf`, `src/builder/os_str.rs:149`, is the
// `OsString::from(name).into()` spelling of the same question). `OsString` has
// three `From` rows and this build coerces a `&OsStr` to the `&str` one beside
// them at an argument position, so `OsString::from(text)` was `E0034` "multiple
// applicable items" over a call rustc answers with `From<&OsStr>`.
//
// `PathBuf::from(OsString)` is the row whose absence refused `serde_core`'s and
// `csv`'s build scripts; with the row and without the argument's type being
// consulted first, those same build scripts read `E0034` — which is why the two
// landed together.

struct S {
    n: i64,
}
struct A;
struct B;

impl From<A> for S {
    fn from(_: A) -> S {
        S { n: 1 }
    }
}
impl From<B> for S {
    fn from(_: B) -> S {
        S { n: 2 }
    }
}

fn main() {
    use std::ffi::{OsStr, OsString};
    use std::path::PathBuf;

    let a = A;
    let b = B;
    println!("{} {}", S::from(a).n, S::from(b).n);

    let text: &OsStr = OsStr::new("alpha");
    let owned = OsString::from(text);
    println!("{}", owned.to_str().unwrap());

    let from_owned = PathBuf::from(OsString::from("/tmp/a"));
    let from_string = PathBuf::from(String::from("/tmp/b"));
    let from_str = PathBuf::from("/tmp/c");
    let into_path: PathBuf = OsString::from("/tmp/d").into();
    println!("{} {} {} {}", from_owned.display(), from_string.display(), from_str.display(), into_path.display());
}
