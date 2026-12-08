// kind = "error"
// code = "E0046"
//
// A trait declares an associated constant and the impl provides none: rustc's
// "not all trait items implemented".
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
}

fn main() {
    println!("{}", 1);
}
