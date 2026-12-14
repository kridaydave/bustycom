// kind = "pass"
// stdout = "2\n2\ndone\n"
// exit = 0
//
// TLDR: two `match`es over the same borrowed option read one payload; the option
// frees its vector once, at the end of `main`.
//
// This is the reported shape: `Option<Vec<String>>` behind a reference, matched
// twice. Bound by value, each arm's binding owned a copy of the vector's three
// words and released the element buffers where the arm ended; `s` released them
// again when it went. Output is complete and correct first, so the only witness is
// the exit — `SIGSEGV` (139) before the fix, 0 after.
// ---
fn main() {
    let s: Option<Vec<String>> = Some(vec![String::from("a"), String::from("b")]);
    match &s {
        Some(v) => println!("{}", v.len()),
        None => println!("none"),
    }
    match &s {
        Some(v) => println!("{}", v.len()),
        None => println!("none"),
    }
    println!("done");
}
