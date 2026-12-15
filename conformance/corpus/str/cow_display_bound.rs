// kind = "pass"
// stdout = "a b\n[x]\n[y]\n"
// exit = 0
//
// `Cow<str>` satisfying `Display` where the *question* is asked rather than the
// value formatted: clap_lex 1.1.2's `ParsedArg::display` returns
// `impl std::fmt::Display + 's` over `self.inner.to_string_lossy()`, and the opaque
// type carries that bound for every caller. `Cow`'s text parameter sits in a
// `?Sized` slot, so its argument is `str` and not `&str` — both spellings name the
// same type, and a bound answered through one of them is answered through the
// other. clap_lex refuses at `lib.rs:392` (E0277) until it is.
// ---
use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt;

struct Arg<'s> {
    inner: &'s OsStr,
}

impl<'s> Arg<'s> {
    fn display(&self) -> impl fmt::Display + 's {
        self.inner.to_string_lossy()
    }
}

fn padded<T: fmt::Display>(value: T) -> String {
    format!("[{}]", value)
}

fn main() {
    let os = OsString::from("a b");
    let arg = Arg { inner: &os };
    println!("{}", arg.display());

    let borrowed: Cow<str> = Cow::Borrowed("x");
    let owned: Cow<str> = Cow::Owned(String::from("y"));
    println!("{}", padded(borrowed));
    println!("{}", padded(owned));
}
