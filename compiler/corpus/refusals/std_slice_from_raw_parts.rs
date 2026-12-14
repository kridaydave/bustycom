// `slice::from_raw_parts` builds a slice from an address and a length, with no
// place behind it: ryu's `Buffer::format_finite` is written this way. Refused by
// name because this build's references carry the place they borrow.
fn first(bytes: &[u8]) -> u8 {
    unsafe { *std::slice::from_raw_parts(bytes.as_ptr(), 1).get_unchecked(0) }
}

fn main() {
    println!("{}", first(&[7u8, 8]));
}
