// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// the `item` fragment specifier is not implemented, so the call is refused by
// name rather than matched as something else
// ---
macro_rules! keep { ($item:item) => { $item } }
keep!(fn helper() -> i64 { 3 });
fn main() { println!("{}", helper()); }
