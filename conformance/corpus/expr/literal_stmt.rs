// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// A literal expression statement evaluates to nothing: rustc accepts it (its
// unused-expression lints fire on paths, not on literals), and this build refuses
// the statement kind.
// ---
fn main() { 1; }
