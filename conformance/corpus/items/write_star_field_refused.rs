// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// The source `*h.b` on the left of an assignment means `*(h.b)` to rustc: a
// write into the box's pointee. This build's place grammar writes leading stars
// and then fields, so that source parses as `(*h).b`. Two different programs, and
// the tree keeps no room between them: the write refuses by name instead.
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
