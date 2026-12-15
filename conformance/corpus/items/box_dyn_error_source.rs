// kind = "pass"
// stdout = "outer\ninner 2\ntrue\n"
// exit = 0
//
// `Error::source` on a `dyn Error`: rustc provides it returning `None`, and an
// impl that was caused by another error overrides it with the inner one. The
// override is read through the object's table, so a build that answered the
// provided `None` for both would print `no source` on the second line, and one
// that could not instantiate the method at all refused the coercion.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Inner {
    n: i64,
}

impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "inner {}", self.n)
    }
}

impl Error for Inner {}

#[derive(Debug)]
struct Outer {
    inner: Inner,
}

impl fmt::Display for Outer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "outer")
    }
}

impl Error for Outer {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.inner)
    }
}

fn main() {
    let e: Box<dyn Error> = Box::new(Outer { inner: Inner { n: 2 } });
    println!("{}", e);
    match e.source() {
        Some(inner) => println!("{}", inner),
        None => println!("no source"),
    }
    let alone: Box<dyn Error> = Box::new(Inner { n: 7 });
    println!("{}", alone.source().is_none());
}
