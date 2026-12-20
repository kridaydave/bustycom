// kind = "error"
// code = "E0530"
//
// `for mut N in v.iter()` with `N` a `use` alias of a unit variant: a binding
// written `mut` may not take the variant's name at all — rustc's "for bindings
// cannot shadow unit variants" — which is the reading `let mut N = …;` already
// gets here.
//
// Before the head asked the classifier this build bound `N` as a mutable local
// and ran the loop.
// ---
enum E {
    A,
    B(u8),
}
use E::A as N;

fn main() {
    let v = vec![E::A, E::B(1)];
    for mut N in v.iter() {}
    println!("{}", v.len());
}
