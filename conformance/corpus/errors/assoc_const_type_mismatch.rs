// kind = "error"
// code = "E0326"
//
// The impl gives the constant a type the trait's declaration does not: the type
// is fixed by the trait, so this is E0326 rather than a mismatch of the value.
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: bool = true;
}

fn main() {
    println!("{}", 1);
}
