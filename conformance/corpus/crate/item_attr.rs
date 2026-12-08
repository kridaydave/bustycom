// kind = "pass"
// stdout = "x\n"
// exit = 0
// ---
// `#[allow(dead_code)]` on an item decides a lint level and nothing about what
// the item means, so this build accepts it, says so in a warning, and compiles
// the program. `#[cfg]` on an item is a decision of its own: it is evaluated, and
// a predicate that does not hold means the item does not exist.
#[allow(dead_code)]
fn main() { println!("x"); }
