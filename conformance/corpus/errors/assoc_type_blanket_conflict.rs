// kind = "error"
// code = "E0119"
//
// An unbounded blanket impl reaches every type, so a concrete impl beside it is a
// conflict — the marker is what would have told them apart, and there is none.
// ---
trait Show {
    fn show(self) -> u32;
}

struct A {
    v: u32,
}

impl<T> Show for T {
    fn show(self) -> u32 {
        1
    }
}

impl Show for A {
    fn show(self) -> u32 {
        0
    }
}

fn main() {
    println!("{}", A { v: 1 }.show());
}
