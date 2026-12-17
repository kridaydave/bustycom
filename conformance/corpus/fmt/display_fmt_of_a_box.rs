// kind = "pass"
// stdout = "hi\n"
// exit = 0
// ---
// `Display::fmt(&self.0, f)` where `self.0: Box<String>`: rustc's blanket
// `impl<T: Display + ?Sized> Display for Box<T>`, forwarding to the pointee.
//
// The floor writes the `Debug` and `Display` forwarding rows a box gets, beside
// the `PartialEq` and `Clone` ones it already carried, so a boxed value passes
// anywhere its pointee does.
use std::fmt::{self, Display};

struct W(Box<String>);
impl Display for W {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

fn main() {
    println!("{}", W(Box::new(String::from("hi"))));
}
