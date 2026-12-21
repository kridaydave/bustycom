// kind = "refuse"
// stdout = "abc\n"
// exit = 0
// code = "BUSTY002"
//
// `str::to_lowercase` is a **Unicode** case mapping in rustc — a `CaseMap` table
// with multi-scalar expansions (`ß`→`ss`) — and this build has no such table. An
// ASCII-only answer would compile and print the wrong bytes on any non-ASCII
// input, which is worse than a refusal; so the call is refused by name, saying what
// is missing rather than claiming (as `E0599` would) that no such method exists.
// ---
fn main() {
    let s = String::from("ABC");
    println!("{}", s.to_lowercase());
}
