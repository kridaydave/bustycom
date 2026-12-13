// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A reference parameter of a generic method, at an element inference has not
// settled. `Wrap { v: 1 }` types its field an open integer, so the call instantiates
// its `&T` parameter at that open integer: the borrow is a reference to a number
// *before* anything says which number it is, and the argument is what settles it.
// Answering that instantiation with the bare type parameter instead left a
// mismatch against `&i32`, which refused every untyped literal passed to a `&T`
// parameter of a method on a generic value — the range `contains` shape included.
// ---
struct Wrap<T> {
    v: T,
}

impl<T> Wrap<T> {
    fn matches(&self, other: &T) -> bool {
        true
    }
}

fn main() {
    let w = Wrap { v: 1 };
    println!("{}", w.matches(&2));
}
