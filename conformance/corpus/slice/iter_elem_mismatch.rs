// kind = "error"
// code = "E0308"
// ---
// The element a `.iter()` yields is the element of the receiver, so declaring the
// answer as `slice::Iter<char>` over a `&[u8]` is rustc's `E0308` against the two
// iterator types. Naming them is what makes the sentence about the program: the
// elements are what differs, but the signature wrote iterators.
fn letters(s: &[u8]) -> core::slice::Iter<char> {
    s.iter()
}

fn main() {
    let a = [1u8, 2];
    let mut it = letters(&a);
    println!("{:?}", it.next());
}
