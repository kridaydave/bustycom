// kind = "error"
// code = "E0308"
//
// The length is the array's, so a `Box<[u8; 4]>` is not a `Box<[u8; 3]>` and
// rustc refuses the pair with `E0308`, this build with the same code. It is the
// direction the unsizing must not swallow: `items/box_unsize_array.rs` is the
// conversion from an array's own length to a boxed slice's, and a row that widened
// to any array would accept this one.
//
// `Box::new` rather than `Box::from` on purpose: `Box::from([1u8, 2, 3])` into
// `Box<[u8; 4]>` is rustc's `E0277` (the `From` impl that would fit is absent),
// and this build answers `E0308` there, which is a code divergence the corpus
// would have to carry as an exemption rather than a row.
// ---
fn main() {
    let x: Box<[u8; 4]> = Box::new([1u8, 2, 3]);
    println!("{}", x.len());
}
