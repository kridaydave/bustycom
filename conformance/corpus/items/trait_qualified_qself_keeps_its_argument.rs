// kind = "error"
// code = "E0308"
//
// The direction the operand-driven selection must not widen: `<W as Pick<u8>>`
// writes the trait's argument down, and the String operand does not fit it.
// rustc reads the qself as the answer and reports `E0308`; a lookup that picked
// by the operand would quietly run the `Pick<String>` impl the path did not
// name.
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
    let a = <W as Pick<u8>>::pick(&w, &String::from("abc"));
    println!("{}", a);
}
