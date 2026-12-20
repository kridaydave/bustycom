// kind = "error"
// code = "E0530"
// ---
//
// The alias spelling of the same refusal, in the whole pattern. `use E::B as X;`
// reaches the tuple variant's constructor, so `X` may not be a binding and rustc
// says `E0530`. Answering it as a unit variant called `X` is the other way to be
// wrong: the enum never declared that name, so the arm read "cannot find variant
// `X` in enum `E`" instead of refusing the bind.
enum E {
    A,
    B(u8),
}

use E::B as X;

fn main() {
    let e = E::B(1);
    match e {
        X => println!("one"),
        E::A => println!("other"),
    }
}
