// kind = "pass"
// stdout = "str=\"hello\" len=5\nstring=\"world\" len=5\nosstring=\"owned\" len=5\nosstr=\"view\" len=4\npathbuf=\"alpha/beta\" len=10\nempty=true false\nword=\"a\" 1\nword=\"bb\" 2\npushed=\"tail-end\"\n"
// exit = 0
//
// `impl AsRef<OsStr>` at every type rustc writes one for: a `&str`, an owned
// `String`, an `OsString` by value and behind a borrow, an `OsStr` view, and a
// `PathBuf` by value and behind a borrow. clap_builder passes a `&str` where
// `impl AsRef<OsStr>` is declared — `find_subcommand(id)`
// (src/builder/command.rs:4340) from `get_used_global_args`, and `aliases_to(name)`
// one call further in — which is the wall this row pins.
//
// This build's `OsStr` owns its text, so the view an `AsRef<OsStr>` conversion
// answers is the receiver's own bytes as a `&str`: the same two words, borrowed
// from the place the receiver already lives in. Nothing is copied and nothing has
// to outlive the statement that asked. rustc's answer is a borrowed `OsStr`; both
// print the same bytes here, because every text type in this build is one UTF-8
// buffer, and `{:?}` of either is the quoted text. The three printings a caller
// writes are all here: the debug view, the length, and `is_empty` — a conversion
// that answered the wrong type would move one of the three.
// ---
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

fn shown<S: AsRef<OsStr>>(s: S) -> String {
    format!("{:?}", s.as_ref())
}

fn measure<S: AsRef<OsStr>>(s: S) -> usize {
    s.as_ref().len()
}

fn empty<S: AsRef<OsStr>>(s: S) -> bool {
    s.as_ref().is_empty()
}

fn main() {
    println!("str={} len={}", shown("hello"), measure("hello"));
    println!("string={} len={}", shown(String::from("world")), measure(String::from("world")));
    let os = OsString::from("owned");
    println!("osstring={} len={}", shown(&os), measure(&os));
    println!("osstr={} len={}", shown(OsStr::new("view")), measure(OsStr::new("view")));
    let p = PathBuf::from("alpha/beta");
    println!("pathbuf={} len={}", shown(&p), measure(&p));
    println!("empty={} {}", empty(""), empty("x"));
    let words: Vec<&str> = vec!["a", "bb"];
    for i in 0..words.len() {
        let w = words[i];
        println!("word={} {}", shown(w), measure(w));
    }
    let mut owned = OsString::from("tail");
    owned.push("-end");
    println!("pushed={}", shown(&owned));
}
