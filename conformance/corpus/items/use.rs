// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// `use std::fmt;` names the shipped `core::fmt` module through the `std`
// re-export: it resolves now that the formatting floor exists. Promoted from a
// `refuse` case in the same commit that raised `min_passed`.
// ---
// `use std::fmt;` resolves against the modules this compiler ships: the module
// exists and has no items yet, so the import resolves and the program runs. An
// item inside it (`use std::fmt::Display;`) is refused by its full path under
// BUSTY002 until the phase that implements it registers it.
use std::fmt;
fn main() { println!("x"); }
