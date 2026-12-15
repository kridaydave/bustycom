// kind = "pass"
// stdout = ""
// exit = 0
//
// `Box<CStr>` is a declaration rustc accepts and this build refused by name until
// `Box<T>` of an unsized `T` became the two-word pointer rustc's is — the address
// and the length, 16 bytes — where this build's `Box<T>` had been one word, so a
// field or a parameter of one was laid out at 8 where rustc says 16. The refusal
// stood where the declaration was, so a `size_of` on the struct never had a number
// to disagree about.
//
// The refusal read the def of the shipped `core::ffi::CStr`, not the spelling: a
// crate's own sized `CStr` is a different def, and a `Box` of it is the one word
// it really is. `Box` of any other type was untouched, `Box<u8>` included. This
// case now pins the other end: the declaration compiles under both compilers.
// ---
struct Holder {
    body: Box<std::ffi::CStr>,
}

fn main() {
    let _ = core::mem::size_of::<Holder>();
}
