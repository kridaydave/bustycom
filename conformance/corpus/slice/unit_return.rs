// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// `-> ()` is the unit type, which is the same program as no return type.
// ---
fn main() -> () { println!("x"); }
