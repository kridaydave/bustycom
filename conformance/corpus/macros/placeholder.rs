// kind = "pass"
// stdout = "a 1\n"
// exit = 0
//
// Was a `refuse` case until the language core landed (#63): a format placeholder is a `core::fmt` call the sysroot reader resolves now.
// Promoted to `pass` in the same commit that raised `min_passed`, as the gate asks.
// ---
fn main() { println!("a {}", 1); }
