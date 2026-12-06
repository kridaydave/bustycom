// kind = "refuse"
// code = "BUSTY002"
// stdout = "a 1\n"
// exit = 0
//
// A format placeholder is a `core::fmt` call, which needs the sysroot metadata
// reader. Refused, not printed with the braces left in.
// ---
fn main() { println!("a {}", 1); }
