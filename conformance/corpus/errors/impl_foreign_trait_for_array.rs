// kind = "error"
// code = "E0117"
//
// `Copy` is a trait the crate does not declare and an array is a type it does not
// declare, so nothing in the impl's sequence is local: rustc refuses with E0117
// (only traits defined in the current crate can be implemented for arbitrary
// types) and busty must refuse with the same code. Coherence is unmodelled in the
// build this case was written against, which accepted the impl.
// ---
impl Copy for [u8; 4] {}

fn main() {
    let a = [1u8; 4];
    println!("{}", a[0]);
}
