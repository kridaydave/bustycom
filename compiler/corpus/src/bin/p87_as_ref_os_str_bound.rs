// `impl AsRef<OsStr>` at every type rustc writes one for — clap_builder's
// `find_subcommand(id)` (`src/builder/command.rs:4340`) passes a `&str` into
// `impl AsRef<OsStr>`, and `aliases_to(name)` asks the same bound one call in.
// This build's `OsStr` owns its text, so the view the conversion answers is the
// receiver's own bytes as a `&str`: borrowed from the place the receiver already
// lives in, never a copy, so the answer cannot outlive its source.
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
