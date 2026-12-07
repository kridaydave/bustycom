// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A generic enum bound to a local and matched by value: the variants are found
// through the instantiation the binding carries, and the match is exhaustive.
// ---
enum Slot<T> {
    Filled(T),
    Empty,
}

fn main() {
    let a: Slot<i64> = Slot::Filled(9);
    let n = match a {
        Slot::Filled(x) => x,
        Slot::Empty => 0,
    };
    println!("{}", n);
}
