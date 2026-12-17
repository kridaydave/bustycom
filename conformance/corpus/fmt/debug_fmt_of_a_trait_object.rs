// kind = "pass"
// stdout = "Show Boom\n"
// exit = 0
//
// `Debug::fmt(object, f)` over a trait object: the trait written is a supertrait
// of the object's own (`Debug` beside `dyn Error`), and rustc's `Self` is the
// object the reference names, so the declared receiver `&Self` *is* the argument.
// The call goes through the object's table, which is flattened over the
// supertrait closure and so carries the row by name.
//
// anyhow's `Error::debug` writes exactly this (`src/fmt.rs:24`). Two rules meet in
// it: a trait-object argument is the reference it is (a build that read it as a
// value expected `&&dyn Error` and reported the program's own argument as wrong),
// and a supertrait's method on an object dispatches through that object's table.
//
// The `{}` around it is what puts the formatter in the line: the output is the
// concrete `Debug` text, so a build that printed the object's address would print
// something else.
// ---
use std::error::Error as StdError;
use std::fmt::{self, Debug, Display};

#[derive(Debug)]
struct Boom;
impl Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "boom")
    }
}
impl StdError for Boom {}

struct Show<'a> {
    inner: &'a (dyn StdError + Send + Sync),
}
impl<'a> Display for Show<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Show ")?;
        Debug::fmt(self.inner, f)
    }
}

fn main() {
    let boom = Boom;
    let show = Show { inner: &boom };
    println!("{}", show);
}
