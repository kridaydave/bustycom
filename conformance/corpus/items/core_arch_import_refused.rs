// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// An import of an item from `core::arch`. This build ships `core` as a module whose
// items are not built, so the import is refused by name. The shape is the one the
// distance-tree fixture's `zmij` 1.0.23 refuses: its `src/stdarch_x86.rs` opens with
// `pub use core::arch::x86_64::*;`, and the names every other module in the crate
// imports from there do not exist — which is a surface gap, not a resolution or a
// visibility one, so this case names the surface at its narrowest.
// ---
use core::arch::x86_64::__m128i;

fn main() {
    println!("{}", 1);
}
