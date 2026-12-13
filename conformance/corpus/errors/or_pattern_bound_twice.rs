// kind = "error"
// code = "E0416"
// ---
//
// A name twice inside one alternative is the impossible pattern, and rustc
// reports it before it compares the alternatives with each other.
enum E {
    A(i32, i32),
    B(i32, i32),
}

fn main() {
    let e = E::A(1, 2);
    match e {
        E::A(x, x) | E::B(x, y) => println!("{} {}", x, y),
    }
}
