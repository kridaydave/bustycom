// kind = "pass"
// stdout = "Boom\n"
// exit = 0
//
// The same call as `box_dyn_debug_fmt_forwarded.rs` with a box whose object
// carries no auto traits: `Debug::fmt(self.0, f)` where `self.0: &Box<dyn Error>`.
// It is the control for the claim that `+ Send + Sync` is not what refuses — the
// bound is nowhere in this program and the wall is the same one, the `Box` layer
// over the object.
//
// The field is a reference here rather than a field read, so the dispatch borrows
// the pair the box still owns through the reference; the box is printed twice to
// show the first call left it whole.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Boom;

impl fmt::Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "boom")
    }
}

impl Error for Boom {}

struct Dump<'a>(&'a Box<dyn Error>);

impl fmt::Debug for Dump<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

fn main() {
    let b: Box<dyn Error> = Box::new(Boom);
    println!("{:?}", Dump(&b));
}
