// kind = "error"
// code = "E0107"
//
// Only a *trailing* run of parameters may be omitted. `Pair<T, S>` with `S` defaulting to `u8`, written
// bare has no default for its first position, so rustc refuses it — "expected at
// least 1 generic argument" — and a build that fills the default run without
// checking the front of the list would silently accept `Pair` as `Pair<_, u8>`
// and lay out a value of an unnameable type. The sibling case
// `struct_default_type_param.rs` is the other side of the same rule: the same
// declaration written `Pair<u8>` is fine.
// ---
struct Pair<T, S = u8> {
    a: T,
    b: S,
}

struct Holder {
    p: Pair,
}

fn main() {
    let h = Holder { p: Pair { a: 1u8, b: 2u8 } };
    println!("{}", h.p.a);
}
