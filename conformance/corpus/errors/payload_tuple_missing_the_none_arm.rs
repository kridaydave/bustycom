// kind = "error"
// code = "E0004"
// ---
// The tuple's two variant arms *do* cover their column — that is the half this
// unit fixed — so the gap is the option's empty tag and rustc names it: `None`.
// Before the element that binds stopped taking its column away, this same program
// was refused `Some(_)`, which named the wrong side. The sentence is rustc's
// own `non-exhaustive patterns: `None` not covered`; an `error` case pins the
// code, so the sentence is reported beside it rather than pinned here.
enum E {
    A,
    B(u8),
}

fn main() {
    let o: Option<(E, u8)> = Some((E::B(4), 9));
    match o {
        Some((E::A, x)) => println!("a {x}"),
        Some((E::B(v), x)) => println!("b {v} {x}"),
    }
}
