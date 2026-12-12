// kind = "error"
// code = "E0277"
//
// A `for` loop over a type with no `impl Iterator`: rustc rejects it with the trait
// bound it cannot satisfy, and this build says the same of a type it declares and
// finds no iterator in.
// ---
struct NotAnIterator {
    n: u32,
}

fn main() {
    let x = NotAnIterator { n: 3 };
    for v in x {
        println!("{}", v.n);
    }
}
