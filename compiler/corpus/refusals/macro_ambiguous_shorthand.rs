// A struct literal whose path is a metavariable, written with a field shorthand
// for a name the expansion binds: the tokens in front of the brace say neither
// "field list" nor "block", and the two readings rename different tokens, so the
// shape is refused rather than picked.
struct Config { debug: bool }
macro_rules! make { ($ty:ident, $v:expr) => {{ let debug = $v; $ty { debug } }} }
fn main() { println!("{}", make!(Config, true).debug); }
