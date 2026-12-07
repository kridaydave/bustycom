// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// An `enum E { A }` declaration compiles: a unit variant of an enum with one variant
// is a shape this layer registers. It was recorded as a refusal when the scoreboard
// was last written, and this case is the one that noticed it had stopped being one.
// ---
enum E { A }
fn main() { println!("x"); }
