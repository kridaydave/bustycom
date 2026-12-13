// kind = "error"
// code = "E0308"
// ---
//
// One name bound by two alternatives with two types: in the same arm a binding
// has one type, so neither `i32` nor `u8` can be the body's `x`.
enum E {
    A(i32),
    B(u8),
}

fn main() {
    let e = E::A(1);
    match e {
        E::A(x) | E::B(x) => println!("{}", x),
    }
}
