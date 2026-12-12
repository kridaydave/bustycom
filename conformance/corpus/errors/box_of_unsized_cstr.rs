// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// `Box<CStr>` is a declaration rustc accepts and this build refuses. rustc's box
// of an unsized type is a two-word pointer — the address and the length, 16 bytes
// — and this build's `Box<T>` is one word, so a field or a parameter of one would
// be laid out at 8 where rustc says 16. Refused by name where the declaration is,
// so a `size_of` on the struct never has a number to disagree about.
//
// The refusal reads the def of the shipped `core::ffi::CStr`, not the spelling: a
// crate's own sized `CStr` is a different def, and a `Box` of it is the one word
// it really is. `Box` of any other type is untouched, `Box<u8>` included.
// ---
struct Holder {
    body: Box<std::ffi::CStr>,
}

fn main() {
    let _ = core::mem::size_of::<Holder>();
}
