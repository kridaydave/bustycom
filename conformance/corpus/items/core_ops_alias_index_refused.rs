// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// The guard on the alias path: `use core::ops;` then `impl ops::Index<usize> for
// S` writes the same module alias the accepted cases use, and `Index` is not a
// row this build has. The alias must not become a way to invent a trait, so the
// refusal stays a surface sentence and names the item (`Index`) rather than
// claiming no such trait exists — rustc compiles this program.
//
// The direct spelling is pinned beside this one by
// `items/core_ops_index_impl_refused`; the two rows differ only in the qualifier.
// ---
use core::ops;

struct S(u8);

impl ops::Index<usize> for S {
    type Output = u8;
    fn index(&self, at: usize) -> &u8 {
        &self.0
    }
}

fn main() {
    println!("{}", S(7)[0]);
}
