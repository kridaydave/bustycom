// kind = "error"
// code = "E0005"
//
// `for E::A in v.iter()` — the variant written as a fully qualified path rather
// than through a `use` alias. The spelling does not decide the reading: the head
// is a pattern over the item either way, and it leaves `E::B` out.
//
// This was `E0004` here, the `match` binder's code for a walk it is asked to
// cover; rustc names a refutable `for` binding `E0005`.
// ---
enum E {
    A,
    B(u8),
}

fn main() {
    let v = vec![E::A, E::B(1)];
    for E::A in v.iter() {}
    println!("{}", v.len());
}
