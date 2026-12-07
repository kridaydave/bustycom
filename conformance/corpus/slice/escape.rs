// kind = "pass"
// stdout = "a\tb\nc\\d\"e\n"
// exit = 0
//
// Escapes are resolved by the front end before the literal reaches codegen, so
// the bytes in the object are the bytes rustc's own `puts` would write.
// ---
fn main() { println!("a\tb\nc\\d\"e"); }
