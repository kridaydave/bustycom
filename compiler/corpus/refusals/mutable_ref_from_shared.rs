// The same pair one level up: a `&mut` return whose only source is a `&self`
// receiver. `&self` reborrows as a shared reference and never as a mutable one, so
// the borrow is refused where it is taken — rustc's E0596 — rather than accepted
// and compiled into a write through a shared reference.
//
// The body used to be `loop {}`: a diverging body proves no source, so rustc
// accepts that spelling and this case was asserting a refusal rustc does not make.
struct S<T> {
    v: T,
}

impl<T> S<T> {
    fn hand_out(&self) -> &mut T {
        &mut self.v
    }
}

fn main() {
    let s = S { v: 5i32 };
    let r = s.hand_out();
    *r = 6;
    println!("{}", s.v);
}
