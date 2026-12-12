// kind = "pass"
// stdout = "7\n9\n11\n6\n3\n"
// exit = 0
//
// `Cell` is the one type here whose value is written **through a shared
// reference**: a source body cannot do that (a `&self` method reads its fields and
// nothing else), so the store is the backend's, and this is the case that proves it
// stores the value's own width — a byte into a byte, a word into a word — rather
// than a pointer's.
// ---
use std::cell::Cell;

struct Counter {
    count: Cell<u8>,
}

fn main() {
    let c = Cell::new(7u8);
    println!("{}", c.get());
    c.set(9);
    println!("{}", c.replace(11));
    println!("{}", c.get());

    let w = Cell::new(5u64);
    w.set(w.get() + 1);
    println!("{}", w.get());

    let h = Counter { count: Cell::new(1) };
    h.count.set(h.count.get() + 2);
    println!("{}", h.count.get());
}
