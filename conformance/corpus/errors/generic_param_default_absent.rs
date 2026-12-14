// kind = "error"
// code = "E0107"
//
// The negative beside the row above: a type with **no** default on either parameter
// still refuses the one-argument spelling, in both compilers. A rule that filled a
// missing position from "whatever the declaration has" would accept this, and the
// corpus would lose the answer `std::collections::HashSet` gets today when a
// program writes one argument for a type that declares two.
// ---
struct NoDefault<T, U> {
    a: T,
    b: U,
}

fn main() {
    let p: NoDefault<u8> = NoDefault { a: 1, b: 2 };
    println!("{} {}", p.a, p.b);
}
