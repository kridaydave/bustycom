// kind = "pass"
// stdout = "{}\n"
// exit = 0
//
// `{{` and `}}` are literal braces: the format string expands to two characters
// and takes no arguments. Promoted from a `refuse` case when `core::fmt` landed —
// the format reader now pairs braces instead of refusing any literal that carries
// one.
// ---
fn main() { println!("{{}}"); }
