// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// `#[cfg]` decides whether an item exists at all; dropping an attribute this
// front end does not understand would be a wrong program, not a missing feature.
// ---
#[allow(dead_code)]
fn main() { println!("x"); }
