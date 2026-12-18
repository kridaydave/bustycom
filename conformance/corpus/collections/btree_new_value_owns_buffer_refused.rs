// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `BTreeMap` of `S` values (a value that owns a buffer needs element glue this build does not have)"
// stdout = "1\n"
// exit = 0
// ---
// A table built with no annotation whose *value* settles on a struct holding a
// `String`. rustc accepts the program; this build refuses it because the table's
// release walks its blocks and nothing inside them, so the text would never go back
// — one lost buffer per entry alive at drop.
//
// This is the half of the guard that keeps the open path from being a hole. The
// constructor names no value, so the check an annotated table gets at its own line
// is asked once the body has settled the arguments, at the line the table was
// built; without it the shape would compile into a table that leaks.
//
// `stdout` is what rustc prints, kept for the day element glue lands.
// ---
use std::collections::BTreeMap;

struct S {
    name: String,
}

fn main() {
    let mut m = BTreeMap::new();
    m.insert("a", S { name: String::from("x") });
    println!("{}", m.len());
}
