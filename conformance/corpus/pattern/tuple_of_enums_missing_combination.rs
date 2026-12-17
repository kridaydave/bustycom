// kind = "error"
// code = "E0004"
//
// ---
// Two arms of a tuple match leave the other two combinations of the columns
// uncovered, which is rustc's `E0004` however many variants each column has.
enum E {
    A,
    B,
}

fn pair(x: (E, E)) -> u32 {
    match x {
        (E::A, E::A) => 1,
        (E::B, E::B) => 2,
    }
}

fn main() {
    println!("{}", pair((E::A, E::B)));
}
