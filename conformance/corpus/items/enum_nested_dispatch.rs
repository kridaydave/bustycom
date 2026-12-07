// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A blanket impl on a two-layer enum instantiation, built from a nested variant
// constructor: the outer type's argument is the inner instantiation, so the bound
// is decided after the construction, not against an open variable.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Leaf {
    n: i64,
}

impl Show for Leaf {
    fn show(&self) -> i64 {
        self.n
    }
}

enum Cell<T> {
    One(T),
}

impl<T: Show> Show for Cell<T> {
    fn show(&self) -> i64 {
        7
    }
}

fn main() {
    let c: Cell<Cell<Leaf>> = Cell::One(Cell::One(Leaf { n: 1 }));
    println!("{}", c.show());
}
