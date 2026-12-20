// kind = "pass"
// stdout = "1 2\nalpha\n/tmp/a /tmp/b /tmp/c /tmp/d\n7 9\n"
// exit = 0
//
// `X::from(arg)` where `X` has more than one `From` impl: the argument's **own
// type** picks the impl, and only the impl whose written input that type unifies
// with answers. rustc selects the conversion by the argument and lets the
// position coerce afterwards, which is why `OsString::from(&OsStr)` is
// `From<&OsStr>` here and not the `From<&str>` row beside it — this build
// *does* coerce a `&OsStr` at an argument position, so counting that fit as
// equal to the exact one read `E0034` on a call rustc answers.
//
// The same tie is what a `From<OsString> for PathBuf` row would have put in
// front of every `PathBuf::from(OsString)` — `serde_core`'s and `csv`'s build
// scripts write exactly that — so this case pins both halves of the mechanism:
// the local type with two impls and the standard-library rows that depend on it.
//
// clap_builder's `impl From<OsStr> for std::path::PathBuf`
// (`src/builder/os_str.rs:149`) is `OsString::from(name).into()` at a `PathBuf`
// position, the line before last.
//
// The last half is the boundary the refusal beside this file must not cross: a
// declaration that *promises* the conversion — `fn convert<T>(t: T) -> S where S:
// From<T>` — is a program rustc compiles, and a parameter argument under that
// promise is not the unsettled shape.
// ---
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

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
impl From<u8> for S {
    fn from(v: u8) -> S {
        S { n: v as i64 }
    }
}
impl From<u16> for S {
    fn from(v: u16) -> S {
        S { n: v as i64 }
    }
}

fn convert<T>(t: T) -> S
where
    S: From<T>,
{
    S::from(t)
}

fn main() {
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
    println!("{} {}", convert(7u8).n, convert(9u16).n);
}
