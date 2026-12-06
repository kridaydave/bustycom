// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A call between two function items: the item set is one this build accepts (two
// functions), and the statement is the thing it does not.
// ---
fn helper() { println!("x"); }
fn main() { helper(); }
