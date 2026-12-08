// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// Writing through a box held in a struct field: the source `*h.b` there is `*(h.b)` in
// rustc, and this build's place grammar writes leading stars and then fields, so the
// form parses as `(*h).b` — a different program. The types prove it (the struct's
// field is a box), so the surface is refused by name instead of taking E0614.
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
