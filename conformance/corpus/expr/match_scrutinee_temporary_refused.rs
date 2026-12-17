// kind = "refuse"
// code = "BUSTY002"
// phrase = "a borrow of a temporary"
// stdout = "4\n"
// exit = 0
//
// The other place the rule does not reach: a `match` scrutinee. `match &make()`
// borrows a slot the statement built, which rustc keeps for the whole `match` and
// this build has no lifetime to name — so the shape is refused by name, exactly as
// it was before the `let` initialiser's extension landed. Extending it here would
// be a second rule, and the brief's sentence is that only the `let` binding's
// initialiser extends.
// ---
enum E {
    A(i64),
    B,
}

fn make() -> E {
    E::A(4)
}

fn main() {
    let n = match &make() {
        E::A(v) => *v,
        E::B => 0,
    };
    println!("{}", n);
}
