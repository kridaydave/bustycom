// kind = "error"
// code = "E0005"
//
// A bare name a `use` bound to a unit variant is that variant, not a binding: the
// `let` matches `E::A` and leaves `E::B` uncovered, which is rustc's `E0005`. Read
// as a binding it compiled a statement that moved the enum and matched nothing.
// ---
enum E {
    A,
    B,
}

use E::A;

fn main() {
    let e = E::B;
    let A = e;
    println!("{}", match e { E::A => 1, E::B => 2 });
}
