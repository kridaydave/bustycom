// kind = "error"
// code = "E0438"
//
// An impl defines a constant its trait does not declare.
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: usize = 3;
    const Q: usize = 4;
}

fn main() {
    println!("{}", u8::M);
}
