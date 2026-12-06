// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// A literal expression statement evaluates to nothing: rustc accepts it with an
// unused-expression warning, and this build refuses the statement kind.
// ---
fn main() { 1; }
