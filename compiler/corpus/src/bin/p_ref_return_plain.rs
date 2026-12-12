// The plain shape the retired `ref_return` refusal named: `fn f(p: &P) -> &P`.
// Registration accepts a reference return exactly when a parameter already is a
// reference to the returned pointee, and the body is then held to borrowing from
// that parameter — this one does, and the caller reads the field through the answer.

struct P {
    x: i32,
}

fn f(p: &P) -> &P {
    p
}

fn main() {
    let p = P { x: 41 };
    println!("{}", f(&p).x);
}
