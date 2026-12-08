// kind = "pass"
// stdout = "x"
// exit = 0
//
// `print!` writes no newline, so a compiler that expanded it as `println!` would
// fail the comparison. Promoted from a `refuse` case when the formatting macros
// landed, in the same commit that raised `min_passed`.
// ---
fn main() { print!("x"); }
