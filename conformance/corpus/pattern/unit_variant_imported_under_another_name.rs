// kind = "pass"
// stdout = "11 7 22 5\n"
// exit = 0
//
// A `use` may give a unit variant a different name in this scope, and the name
// is still that variant in a pattern. Reading the name back as a path — which is
// what asking the enum for a variant *called* `N` does — finds nothing, so both
// spellings below were refused: `E0308` for the prelude's `None` and `E0599`
// "cannot find variant `Q` in enum `E`" for a local one, on programs rustc
// builds. The whole pattern and the tuple element are the same question, and the
// answer is the variant's own name in the enum that declares it.
//
// `use std::option::Option::None as N;` is the spelling that also reaches a
// built-in shape: `Option<T>` is a tag beside its payload here rather than an
// `Adt`, so the alias's enum and the scrutinee's have to be compared through
// `option_elem`, not only through `decompose`.
// ---
enum E {
    A,
    B(u8),
}

use E::A as Q;
use std::option::Option::None as N;

fn main() {
    let a: Option<u8> = None;
    let whole = match a {
        N => 11,
        _ => 0,
    };
    let (p, q): (Option<u8>, Option<u8>) = (None, Some(7));
    let element = match (p, q) {
        (N, Some(k)) => k as i32,
        _ => 0,
    };
    let x = E::A;
    let whole_variant = match x {
        Q => 22,
        _ => 0,
    };
    let as_element = match (x, 5u8) {
        (Q, k) => k as i32,
        _ => 0,
    };
    println!("{whole} {element} {whole_variant} {as_element}");
}
