// `as_ptr` on a scalar's reference: a `&u8` has no such method, and a scalar's
// address is the borrow itself cast, not a sequence's data word. Accepting one
// would invent a method rustc refuses, which is why the sequence arms in the
// checker match a sequence's own type and nothing wider.
fn main() {
    let n = 1u8;
    let r = &n;
    println!("{}", r.as_ptr() as usize);
}
