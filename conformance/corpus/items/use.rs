// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// `use std::fmt;` names the shipped `core::fmt` module through the `std`
// re-export: it resolves now that the formatting floor exists. Promoted from a
// `refuse` case in the same commit that raised `min_passed`.
// ---
use std::fmt;
fn main() { println!("x"); }
