// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// Writing through a box held in a struct field: `*h.b` on the left of an assignment
// is `*(h.b)` in rustc, and it is the same program here now that a `*`-write is its
// own expression: the store goes through the box's pointee, and `h.b.v` reads the
// value that was written.
// ---
struct P {
    v: i64,
}

struct H {
    b: Box<P>,
}

fn main() {
    let mut h = H { b: Box::new(P { v: 1 }) };
    *h.b = P { v: 4 };
    println!("{}", h.b.v);
}
