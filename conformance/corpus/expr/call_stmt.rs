// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// Was a `refuse` case until the language core landed (#63): the call statement is compiled now.
// Promoted to `pass` in the same commit that raised `min_passed`, as the gate asks.
// ---
fn helper() { println!("x"); }
fn main() { helper(); }
