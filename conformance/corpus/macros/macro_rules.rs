// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// `macro_rules!` is a definition the expansion phase would have to honour; this
// build refuses it by name rather than compiling a crate whose macro it ignored.
// ---
macro_rules! m { () => {} }
fn main() { println!("x"); }
