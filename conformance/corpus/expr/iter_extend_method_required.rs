// kind = "error"
// code = "E0046"
//
// The other half of `iter_from_iterator_extend.rs`: a trait is a promise, so an
// `impl Extend<u8> for Bag` that writes no `extend` is rustc's E0046 rather than an
// empty trait that compiles. The required set comes from the declaration, so this
// row fails the moment `core::iter::Extend` stops declaring `extend`.
// ---
struct Bag {
    total: u32,
}

impl Extend<u8> for Bag {}

fn main() {
    let b = Bag { total: 0 };
    println!("{}", b.total);
}
