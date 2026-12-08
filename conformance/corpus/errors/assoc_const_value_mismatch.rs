// kind = "error"
// code = "E0308"
//
// The declared type is the trait's, and the initialiser's value does not fit it.
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: usize = true;
}

fn main() {
    println!("{}", 1);
}
