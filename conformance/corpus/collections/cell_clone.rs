// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `Cell<T>: Clone` for a `Copy` element copies the cell's value
// ---
use std::cell::Cell;

fn main() {
    let a: Cell<u8> = Cell::new(3);
    let b = a.clone();
    a.set(4);
    println!("{}", b.get());
}
