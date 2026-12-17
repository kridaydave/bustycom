// kind = "pass"
// stdout = "11\n"
// exit = 0
//
// `&make()[0]` where `M` has this crate's own `Index`: the borrow of an indexed
// temporary is rustc's temporary-lifetime extension, because the `let` binding
// keeps `make()`'s value alive for the rest of the block. rustc compiles this and
// prints 11, and so does this build now: the temporary takes a slot the enclosing
// block releases where it ends, rather than one the statement releases.
//
// The case keeps its name because a case is promoted in place and never renamed —
// the scoreboard counts it by name, and the name is the history of the wall.
// ---
use std::ops::Index;

struct M {
    v: Vec<i64>,
}

impl Index<usize> for M {
    type Output = i64;

    fn index(&self, at: usize) -> &Self::Output {
        &self.v[at]
    }
}

fn make() -> M {
    M { v: vec![11, 22] }
}

fn main() {
    let t = &make()[0];
    println!("{}", *t);
}
