// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// Was a `refuse` case until the expansion phase learned `macro_rules!`: a
// definition that nothing invokes is a row and produces nothing, so the program
// prints what any other program prints. Promoted in the same commit that raised
// `min_passed`, as the gate asks.
// ---
macro_rules! m { () => {} }
fn main() { println!("x"); }
