// kind = "refuse"
// code = "BUSTY002"
// phrase = "its one method returns `&[u8]`, and a function that returns a slice is refused"
// stdout = "3\n[104, 195, 169]\n"
// exit = 0
//
// `std::os::unix::ffi::OsStrExt` stays a named refusal, and unlike its owned twin
// (`std::os::unix::ffi::OsStringExt`, which is a model) the wall is a *method
// signature*, not the import:
//
//     fn as_bytes(&self) -> &[u8]
//
// A function whose declared return is a slice is refused by name
// (`busty-resolve`: "a function that returns a reference (`&[u8]`)"), and the
// refusal is not about the receiver being `&self` — `fn text(&self) -> &str` and
// `fn num(&self) -> &u32` both register, and `s.as_bytes()` as a *call* resolves.
// It is the returned fat pointer: `serde`'s use is
// `self.as_bytes()` on a `&OsStr` (`src/core/ser/impls.rs:938`), which is exactly
// that signature, so the trait cannot be declared with the method it exists for.
// A trait with an invented method in its place would be a different trait.
//
// The module tree is real — `std::os`, `std::os::unix` and `std::os::unix::ffi`
// all resolve, which is why this refusal names `OsStrExt` in `std::os::unix::ffi`
// rather than failing one segment earlier — and the sentence carries the cause in
// the diagnostic itself (`NOT_BUILT_REASONS` in `busty-resolve`), which the
// `phrase` above pins. The program below is the `pass` it
// becomes, same path with `kind` flipped, in the commit that lets a function
// return a slice; it prints `3` and the three bytes under rustc today.
// ---
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

fn main() {
    let text = OsString::from_vec(vec![b'h', 0xC3, 0xA9]);
    let bytes = text.as_os_str().as_bytes();
    println!("{}", bytes.len());
    println!("{:?}", bytes);
}
