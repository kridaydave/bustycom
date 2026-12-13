// kind = "pass"
// stdout = "3 4 -1\n"
// exit = 0
//
// `Slot::Full(n) | Slot::Sparse(n)`: one name bound by both alternatives, read
// once by the arm's body. The two variants hold it in the same field, and the
// binding has to be assigned on whichever path the match took.
// ---
enum Slot {
    Full(i32),
    Sparse(i32),
    Empty,
}

fn value(slot: Slot) -> i32 {
    match slot {
        Slot::Full(n) | Slot::Sparse(n) => n,
        Slot::Empty => -1,
    }
}

fn main() {
    println!("{} {} {}", value(Slot::Full(3)), value(Slot::Sparse(4)), value(Slot::Empty));
}
