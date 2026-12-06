// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// rustc compiles a crate with a `struct` in it; this build compiles only function
// items, so the refusal is the whole item, by name.
// ---
struct S;
fn main() { println!("x"); }
