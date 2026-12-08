// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// an expansion that calls another macro twice: expansion runs to a fixpoint
// over its own output
// ---
macro_rules! double { ($x:expr) => { $x * 2 }; }
macro_rules! quadruple { ($x:expr) => { double!(double!($x)) }; }
fn main() {
    println!("{}", quadruple!(3));
}
