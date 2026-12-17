// kind = "error"
// code = "E0425"
//
// `core::u32::BITS` is not a name in the module: rustc's primitive modules carry the
// type's `MIN` and `MAX` and nothing else, and `BITS` is an associated constant of
// the type, which is spelled `u32::BITS`. A module built to answer `MAX` must not
// answer more than rustc's.
// ---
fn main() {
    let bits = core::u32::BITS;
    println!("{}", bits);
}
