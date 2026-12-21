// kind = "pass"
// stdout = "5 3\n"
// exit = 0
//
// A trait-qualified call with two impls of one trait at two argument lists:
// rustc selects the impl by the operand's own type, so the `u8` operand reaches
// `Pick<u8>` and the `String` operand `Pick<String>`. The qualified spelling
// `Pick::pick(&w, &x)` writes the receiver as its first argument and is not a
// method call; a lookup that read only the receiver's `Self` would answer
// whichever impl was declared first and then report `E0308` on the String call.
// `items/trait_method_args_pick_impl.rs` is the method-call form of the same
// rule; this is the qualified form, where the operand is behind the `&T` the
// method declares.
// ---
struct W {
    v: u8,
}

trait Pick<T> {
    fn pick(&self, t: &T) -> u8;
}

impl Pick<u8> for W {
    fn pick(&self, t: &u8) -> u8 {
        *t
    }
}

impl Pick<String> for W {
    fn pick(&self, t: &String) -> u8 {
        t.len() as u8
    }
}

fn main() {
    let w = W { v: 0 };
    let a = Pick::pick(&w, &5u8);
    let b = Pick::pick(&w, &String::from("abc"));
    println!("{} {}", a, b);
}
