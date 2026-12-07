// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// An inline `mod m {}` declares an empty module: a name in the crate root and
// nothing under it. A crate with a `mod` item used to be refused whole; this is the
// case that noticed when it stopped being refused.
// ---
mod m {}
fn main() { println!("x"); }
