// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// The source `*h.b` on the left of an assignment means `*(h.b)` to rustc — a write
// into the box's pointee — and that is what it means here: the `*`-write is its own
// expression, so the star applies to the field, not to `h`.
// ---
struct P {
    v: i64,
}

struct H {
    b: Box<P>,
}

fn set(h: &mut H) {
    *h.b = P { v: 4 };
}

fn main() {
    let mut h = H { b: Box::new(P { v: 1 }) };
    set(&mut h);
    println!("{}", h.b.v);
}
