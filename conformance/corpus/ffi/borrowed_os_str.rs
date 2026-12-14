// kind = "pass"
// stdout = "len=2 first=\"alpha\" second=\"beta\"\ntext=beta\njoined=alpha-beta-\ni0=\"alpha\" i1=\"beta\"\nmapped=2 z=\"beta\"\nchained=alpha:beta\nsame=true\n"
// exit = 0
// ---
// `&OsStr` as an element: a vector holds borrows, reads one back by index in a
// statement whose end releases it, and a chain over a `Vec<OsString>` hands its
// closure `&OsString` so `|s| s.as_os_str()` answers the borrow instead of a copy
// of the text the vector still names.
//
// The three shapes are clap_lex's own: `ParsedArg`'s borrowed field, its
// `remaining()` accumulator, and the `impl Iterator<Item = &'s OsStr>` that
// function returns. Every line is what rustc prints for the same source.
use std::ffi::{OsStr, OsString};

fn remaining<'s>(items: &'s Vec<OsString>) -> impl Iterator<Item = &'s OsStr> {
    items[0..].iter().map(|s| s.as_os_str())
}

fn main() {
    let a = OsString::from("alpha");
    let b = OsString::from("beta");
    let ra: &OsStr = &a;
    let rb: &OsStr = &b;
    let mut v: Vec<&OsStr> = Vec::new();
    v.push(ra);
    v.push(rb);
    println!("len={} first={:?} second={:?}", v.len(), v[0], v[1]);
    println!("text={}", v[1].to_str().unwrap());
    let mut joined = String::new();
    for x in v.iter() {
        joined.push_str((*x).to_str().unwrap());
        joined.push_str("-");
    }
    println!("joined={}", joined);
    println!("i0={:?} i1={:?}", v[0], v[1]);

    let items: Vec<OsString> = vec![OsString::from("alpha"), OsString::from("beta")];
    let mapped: Vec<&OsStr> = items.iter().map(|s| s.as_os_str()).collect();
    println!("mapped={} z={:?}", mapped.len(), mapped[1]);

    let mut chained = String::new();
    for s in remaining(&items) {
        if !chained.is_empty() {
            chained.push_str(":");
        }
        chained.push_str(s.to_str().unwrap());
    }
    println!("chained={}", chained);
    println!("same={}", mapped[0] == v[0]);
}
