// kind = "refuse"
// code = "BUSTY002"
// stdout = "20\n"
// exit = 0
//
// `helper` declares `Doubling` and implements it for `u32`; this program imports the
// trait and calls the method on a literal. rustc compiles it and prints `20`. This
// build reads the dependency's image, and that image carries the trait's *name* and
// not its impls, so the call is refused by the crate that holds the body rather than
// answered with a method rustc would find.
//
// Nothing else in this file builds a value or calls a function: the one statement
// is the call, so the row can only pass on that call's resolution and the symbol the
// dependency already emitted for it. `foreign_fn_call.rs` is the half that does
// cross, so the two rows tell the image's functions from its methods.
// ---
use helper::Doubling;

fn main() {
    println!("{}", 10u32.doubled());
}
