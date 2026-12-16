// kind = "pass"
// stdout = "3\n5\n"
// exit = 0
//
// rustc gives a block's `use` the block's scope, so an item the same block declares
// resolves the imported name — in its signature and in its body. `memchr` depends on
// it: its `unsafe_ifunc!` arm writes `use core::sync::atomic::{AtomicPtr, Ordering};`
// beside the `static FN` whose type names `AtomicPtr`.
//
// The two shapes below are the two lookups that had no block scope: a bare type name,
// and a generic type applied to arguments. A `static`'s *declared* type takes the same
// scope by the same change, but a `static` whose *initialiser* names something the
// block imported reaches a different resolver — the constant folder — which this unit
// does not touch.
//
// The direction rustc refuses is unchanged: a `use` in one block is not a name in the
// next function, and the neighbouring function still answers E0433.
// ---
fn plain_name() -> u32 {
    use std::num::NonZeroU32;
    fn take(n: NonZeroU32) -> u32 {
        n.get()
    }
    take(NonZeroU32::new(3).unwrap())
}

fn applied_to_arguments() -> u32 {
    use std::cell::RefCell;
    fn filled(c: RefCell<u32>) -> u32 {
        *c.borrow()
    }
    filled(RefCell::new(5))
}

fn main() {
    println!("{}", plain_name());
    println!("{}", applied_to_arguments());
}
