// kind = "pass"
// stdout = "5\n6\n"
// exit = 0
//
// `impl core::ops::IndexMut` beside the `Index` impl it inherits `Output` from,
// which is `serde_json`'s `Map` in miniature (`src/map.rs:476`): the key is a
// reference (`IndexMut<&Q>`), the subtrait names no associated type of its own,
// and both impls write the *same* where-clause.
//
// That last part is the whole case. `IndexMut<Idx>: Index<Idx>` owes
// `Grid: Index<&Q>` for the impl's own `Q`, and the answer is the sibling impl
// whose `where Q: Key` the outer impl already wrote — not an impl row for every
// `Q`. A build that asked the sibling row's bound of the open parameter refused
// `E0277 the trait bound Grid: Index<&{type parameter}> is not satisfied` on a
// pair rustc accepts. `items/index_mut_impl_called` is the same trait with a
// concrete argument and no bound on it, which asks the row nothing.
//
// The read is the operator's, not a written `.index(..)`: `g[&1usize] + 1` is
// `Index::index(&g, &1usize)`'s output copied, which is the shape a container
// answers. A *write* through the index (`g[&1usize] = 7`, rustc's
// `index_mut`) is still refused — the sequence walk owns the assignment form —
// so this case pins the surface the trait impl needs, not the lowering.
// ---
use core::ops;

trait Key {}

impl Key for usize {}
impl Key for str {}

struct Grid {
    cell: u8,
}

impl<Q: Key + ?Sized> ops::Index<&Q> for Grid {
    type Output = u8;
    fn index(&self, _key: &Q) -> &u8 {
        &self.cell
    }
}

impl<Q: Key + ?Sized> ops::IndexMut<&Q> for Grid {
    fn index_mut(&mut self, _key: &Q) -> &mut u8 {
        &mut self.cell
    }
}

fn main() {
    let g = Grid { cell: 5 };
    println!("{}", g[&1usize]);
    println!("{}", g[&1usize] + 1);
}
