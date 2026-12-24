// The same value-position read inside a trait impl — `impl AsRef<str>` returning
// `(**self)` where the declared type is `&str`. rustc reads the deref call's
// reference as the value and refuses `expected &str, found str` (E0308); the
// `impl AsRef<[u8]>` form that calls a *method* on the place stays a program in
// `src/bin/p120_deref_target_readers.rs`.
use std::ops::Deref;

struct Text(String);

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        (**self)
    }
}

fn main() {
    let t = Text("hi".into());
    println!("{}", t.as_ref().len());
}
