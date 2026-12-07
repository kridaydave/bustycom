// kind = "refuse"
// code = "BUSTY002"
// stdout = "x"
// exit = 0
//
// `print!` writes no newline, so a compiler that expanded it as `println!` would
// pass a stdout comparison only by accident. The refusal names the whole path.
// ---
fn main() { print!("x"); }
