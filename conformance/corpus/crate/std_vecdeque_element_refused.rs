// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// The ring holds an element's bytes and frees nothing inside them, so a
// `VecDeque<String>` would leak one buffer per element alive at drop — rustc's
// frees each. Refused **by name at the instantiation**, and on the element rather
// than on any method: what this build is missing is element glue, not a queue
// operation, and a program that learns that can hold a `&str` or a struct of
// numbers instead.
// ---
use std::collections::VecDeque;

fn main() {
    let mut d: VecDeque<String> = VecDeque::new();
    d.push_back(String::from("a"));
    println!("{}", d.len());
}
