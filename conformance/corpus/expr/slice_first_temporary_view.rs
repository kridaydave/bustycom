// kind = "pass"
// stdout = "Some(55) Some(66)\nSome(97) Some(100)\nfirst byte 122\nNone\nNone\nSome('o')\n"
// exit = 0
//
// `first`/`last` on a sequence that is a **value**, not a place: the view a method
// hands back — `as_slice` off a `slice::Iter`, `as_bytes` off a `&str` — is the pair
// of words `get` reads, and copying that pair into the statement's slot is a copy of
// the view rather than a second owner of the buffer behind it. That is the
// read-context split `std::ops::Index` takes for an output that owns no buffer
// (#1201), and it is what `proc-macro2` 1.0.107 writes in `Literal::byte_string`
// (`src/fallback.rs:1101`): `bytes.as_slice().first()`, over the `slice::Iter` its
// `while let Some(&b) = bytes.next()` loop holds.
//
// The empty view answers `None` from the bounds check alone, and `last`'s index is
// the length minus one, which wraps to `usize::MAX` and misses the bound by the same
// arithmetic rustc's `checked_sub` does. `chars().last()` is here because the
// iterator consumers and the slice ends are read by callers as one surface.
// ---
fn main() {
    let bytes = [0u8, 55, 66];
    let mut it = bytes.iter();
    it.next();
    println!("{:?} {:?}", it.as_slice().first(), it.as_slice().last());
    println!("{:?} {:?}", "abcd".as_bytes().first(), "abcd".as_bytes().last());
    match "z".as_bytes().first() {
        Some(b) => println!("first byte {}", b),
        None => println!("none"),
    }
    println!("{:?}", "".as_bytes().first());
    println!("{:?}", "".as_bytes().last());
    println!("{:?}", "héllo".chars().last());
}
