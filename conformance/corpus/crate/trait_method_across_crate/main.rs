// kind = "pass"
// stdout = "20\n"
// exit = 0
//
// `helper` declares `Doubling` and implements it for `u32`; this program imports the
// trait and calls the method on a literal. The impl the call runs is the
// dependency's own body, and the dependency's metadata image carries it as a
// `trait-method` record — the trait path, the self type, and the symbol it emitted
// — so the call resolves through the trait the program imported, exactly as a call
// to a trait method this crate declares does.
//
// Nothing else in this file builds a value or calls a function: the one statement
// is the call, so the row can only pass on that call's resolution and the symbol
// the dependency already emitted for it. `foreign_fn_call` is the free-function
// half, so the two rows tell the image's functions from its methods.
// ---
use helper::Doubling;

fn main() {
    println!("{}", 10u32.doubled());
}
