// kind = "error"
// code = "E0005"
//
// `for N in v.iter()` with `use E::A as N`: the head's name resolves to a unit
// variant, so it is a pattern over the item and not a fresh binding — and it
// leaves `E::B` out, which rustc refuses as "refutable pattern in `for` loop
// binding".
//
// Read as a binding the head matched every item: this build compiled and ran the
// loop where rustc refuses it. The `let` position and the closure-parameter
// position already asked; the `for` head took its name straight to a local.
// ---
enum E {
    A,
    B(u8),
}
use E::A as N;

fn main() {
    let v = vec![E::A, E::B(1)];
    for N in v.iter() {}
    println!("{}", v.len());
}
