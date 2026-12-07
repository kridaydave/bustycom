// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// rustc's macro hygiene keeps the macro's `x` and the call site's `x` apart, and
// prints 1. This build has no hygiene, so it refuses the expansion by name rather
// than resolve the caller's `x` to the macro's local and print 7.
// ---
macro_rules! with_x { ($e:expr) => {{ let x = 7; $e }} }
fn main() {
    let x = 1;
    println!("{}", with_x!(x));
}
