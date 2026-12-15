// kind = "pass"
// stdout = "\"hello\"\n\"a\\\"b\\n\\t\u00e7\"\nError(\"boom\")\n4\n"
// exit = 0
//
// `Box<str>` formats as the text it owns: rustc's `Debug for Box<T>` forwards to
// the pointee, so `{:?}` of the box is `str`'s quoted form, escapes and all.
// serde_core writes exactly this in `de/value.rs` — `type ErrorImpl = Box<str>`
// and `debug.field(&self.err)` — where the field goes through a `T: Debug`
// parameter and so asks the trait for `Box<str>` rather than formatting it in
// place. Both paths are asked here: the direct `{:?}` of the box, and the boxed
// text handed to `DebugTuple::field`.
//
// Red on master's bustc: `the trait bound `Box<str>: Debug` is not satisfied` at
// the `field` call, and `formatting a `Box<str>` with `Debug` … is not
// implemented` for the direct one.
// ---
use std::fmt;

struct Error {
    err: Box<str>,
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut d = f.debug_tuple("Error");
        d.field(&self.err);
        d.finish()
    }
}

fn main() {
    let plain: Box<str> = Box::from("hello");
    println!("{:?}", plain);
    let escaped: Box<str> = Box::from("a\"b\n\t\u{e7}");
    println!("{:?}", escaped);
    let e = Error { err: Box::from("boom") };
    println!("{:?}", e);
    println!("{}", e.err.len());
}
