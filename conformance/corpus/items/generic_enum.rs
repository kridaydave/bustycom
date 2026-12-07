// kind = "pass"
// stdout = "9\n0\n"
// exit = 0
//
// A generic enum: two instantiations of one variant set, matched by value.
// ---
enum Slot<T> {
    Filled(T),
    Empty,
}

fn read(slot: Slot<i64>) -> i64 {
    match slot {
        Slot::Filled(n) => n,
        Slot::Empty => 0,
    }
}

fn main() {
    let a: Slot<i64> = Slot::Filled(9);
    let b: Slot<i64> = Slot::Empty;
    println!("{}", read(a));
    println!("{}", read(b));
}
