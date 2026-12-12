// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// an `ident` immediately before a brace opens a struct literal's field list — a name
// cannot take a block — so a shorthand for a name the expansion binds is written out.
// `serde`'s `primitive_deserializer!` writes `$name { value, marker }`.
// ---
struct Config { debug: bool }
macro_rules! make { ($ty:ident, $v:expr) => {{ let debug = $v; $ty { debug } }} }
fn main() { println!("{}", make!(Config, true).debug); }
