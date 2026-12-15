// kind = "error"
// code = "E0507"
//
// A `&` pattern copies the pointee out of the borrow, so the pointee has to be
// `Copy`. `P` owns a `String`, and rustc refuses the binding with `E0507`:
// "cannot move out of `*r` which is behind a shared reference". Binding the
// struct's words here would hand one allocation to two owners.
// ---
struct P {
    a: u8,
    b: String,
}

fn main() {
    let p = P { a: 1, b: String::from("x") };
    let r = &p;
    let &x = r;
    println!("{}", x.a);
}
