// kind = "error"
// code = "E0277"
// ---
// `io::Error::new`'s payload is `E: Into<Box<dyn Error + Send + Sync>>` in rustc,
// so a number is `E0277` — an integer is `Display` but is not an error. The
// std surface keeps the payload as its rendering and bounds it with the set that
// can be checked here (`&str`, `String`, and any `core::error::Error`), so the
// same program is refused with the same code rather than compiled and printed.
// The sentence names this build's stand-in trait, `io::ErrorPayload`, in place of
// rustc's `Into<Box<…>>`: the code is rustc's, the wording is not.
use std::io;

fn main() {
    let error = io::Error::new(io::ErrorKind::Other, 7);
    println!("{}", error);
}
