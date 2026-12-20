// kind = "error"
// code = "E0004"
// ---
// The other side of the pair: multiplying the payload tuple's columns must not
// turn a gap into coverage. `Some((E::B(v), x))` has no arm here, and rustc
// names the same `E0004`. rustc's witness for this shape is the element that is
// missing (`Some((E::B(_), _))`); this build names the tag (`Some(_)`), which is
// coarser than rustc's and never says a value is covered that is not.
enum E {
    A,
    B(u8),
}

fn main() {
    let o: Option<(E, u8)> = Some((E::B(4), 9));
    match o {
        Some((E::A, x)) => println!("a {x}"),
        None => println!("none"),
    }
}
