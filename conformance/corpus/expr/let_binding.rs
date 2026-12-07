// kind = "pass"
// stdout = ""
// exit = 0
//
// Was a `refuse` case until the language core landed (#63): a `let` is a local the MIR builder emits now.
// Promoted to `pass` in the same commit that raised `min_passed`, as the gate asks.
// ---
fn main() { let x = 1; }
