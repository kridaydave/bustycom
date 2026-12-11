// kind = "pass"
// stdout = "true true ParsedArg { inner: \"abc\" } true\ntrue\n"
// exit = 0
//
// A struct deriving the ordering and hash traits over a `&OsStr` field —
// clap_lex's `ParsedArg { inner: &'s OsStr }`: `PartialOrd`/`Ord` compare
// through the reference in the text's byte order, `Hash` mixes the pointee,
// and `Clone` copies the reference. `OsStr`/`OsString` carry those impls in
// this build as rustc's do.
// ---
use std::ffi::{OsStr, OsString};
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct ParsedArg<'s> {
    inner: &'s OsStr,
}

fn main() {
    let o1 = OsString::from("abc");
    let o2 = OsString::from("abd");
    let s1: &OsStr = &o1;
    let s2: &OsStr = &o2;
    let p1 = ParsedArg { inner: s1 };
    let p2 = ParsedArg { inner: s2 };
    let p1c = p1.clone();
    println!("{} {} {:?} {}", p1 == p1c, p1 < p2, p1, p1.cmp(&p2) == std::cmp::Ordering::Less);
    let mut h1 = std::collections::hash_map::DefaultHasher::new();
    p1.hash(&mut h1);
    let mut h2 = std::collections::hash_map::DefaultHasher::new();
    p1c.hash(&mut h2);
    println!("{}", h1.finish() == h2.finish());
}
