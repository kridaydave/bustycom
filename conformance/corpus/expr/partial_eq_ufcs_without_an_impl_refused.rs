// kind = "error"
// code = "E0277"
//
// The genuinely-unsatisfied case, and the row that keeps the refusal honest: a type
// that really has no `PartialEq` must still be told so, by name. rustc's is
// ``can't compare `No` with `_` ``; this build's sentence is its own, but the two
// clauses of it have to be true — the bound is not satisfied, and no impl names it.
// ---
struct No {
    a: u8,
}

fn main() {
    println!("{}", PartialEq::eq(&No { a: 1 }, &No { a: 1 }));
}
