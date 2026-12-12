// A struct literal whose path is a metavariable, written with a field shorthand for
// a name the expansion binds. An `ident` immediately before a brace is a field list
// — a name cannot take a block — so `$ty { debug }` is `$ty { debug: debug }`, and
// only the value renames.
struct Config { debug: bool }
macro_rules! make { ($ty:ident, $v:expr) => {{ let debug = $v; $ty { debug } }} }
pub fn main() { println!("{}", make!(Config, true).debug); }
