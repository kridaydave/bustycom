// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// A plain type alias names an existing type: the item parses, registers its name
// in the type namespace, and expands at every use.
// ---
type T = u8;
fn main() { println!("x"); }
