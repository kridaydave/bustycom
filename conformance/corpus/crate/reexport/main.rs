// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A `pub use` in one file, read through an import in another: the import resolves
// against a name a second import binds, so resolution has to reach a fixpoint rather
// than read the declarations once.
// ---
mod facade;
mod shapes;

use crate::facade::P;

fn main() {
    let p = P::new(3, 4);
    println!("{}", p.x);
}
