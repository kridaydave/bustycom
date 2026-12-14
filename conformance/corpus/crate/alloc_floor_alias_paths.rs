// kind = "pass"
// stdout = "borrowed 4\n"
// exit = 0
//
// The floor items rustc declares in `alloc` and this build declared only under
// `std`/`core`: `alloc::fmt`'s alignment, argument list and the three traits,
// `alloc::ffi::NulError` and the seven `alloc::str` names. A crate binds `alloc`
// with `extern crate alloc;`, and every one of these paths answered at
// `std::…`/`core::…` and was refused here — "`alloc::str` ships as a module and its
// items are not built yet" — because rustc's `alloc` re-exports `core::fmt` and
// `core::str` whole and this build's `alloc` mirror listed three names of one module
// and nothing of the other two.
//
// `from_utf8` and `FromStr` are reached by name here: their rows are values and
// traits respectively, and a mirror that bound one namespace only would answer the
// `use` and refuse the call.
// ---
extern crate alloc;

use alloc::ffi::NulError;
use alloc::fmt::{Alignment, Arguments, Debug, Error, Write};
use alloc::str::{from_utf8, from_utf8_unchecked, CharIndices, Chars, FromStr, Split, Utf8Error};

struct Digits(u32);

impl FromStr for Digits {
    type Err = ();
    fn from_str(text: &str) -> Result<Digits, ()> {
        match text.len() {
            1 => Ok(Digits(4)),
            _ => Err(()),
        }
    }
}

fn main() {
    match Digits::from_str("x") {
        Ok(digits) => println!("borrowed {}", digits.0),
        Err(_) => println!("refused"),
    }
    let bytes: &[u8] = b"ab";
    let _checked: fn(&[u8]) -> Result<&str, Utf8Error> = from_utf8;
    let _unchecked: unsafe fn(&[u8]) -> &str = from_utf8_unchecked;
    let _ = bytes;
}
