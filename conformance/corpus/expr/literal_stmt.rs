// kind = "pass"
// stdout = ""
// exit = 0
//
// Was a `refuse` case until the language core landed (#63): a literal statement lowers now.
// Promoted to `pass` in the same commit that raised `min_passed`, as the gate asks.
// ---
fn main() { 1; }
