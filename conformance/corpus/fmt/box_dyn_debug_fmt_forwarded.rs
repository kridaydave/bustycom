// kind = "pass"
// stdout = "Boom\n"
// exit = 0
//
// `Debug::fmt(&self.0, f)` where `self.0: Box<dyn Error + Send + Sync>` — anyhow's
// `impl Debug for BoxedError` (`src/wrapper.rs:63`), and the shape every crate that
// boxes an error writes. rustc reaches alloc's `impl<T: ?Sized + Debug> Debug for
// Box<T>`, whose body forwards to the pointee, so the call is the rendering `{:?}`
// of `&Box<dyn …>` already writes: a dispatch through the object's own table over
// the pair the box owns, borrowed.
//
// The bounds beside the trait are not part of the question — the next case is the
// same program with no `+ Send + Sync` — and the `Box` layer is: a build that
// answered the reference to the object and then asked for an impl for `Box<dyn
// …>: Debug` refused with `Debug::fmt has no impl for it`.
//
// The wrapper is `repr`-free on purpose: the field is read through `&self`, so the
// pair is the box's, and the box is released exactly once when the wrapper drops.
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

struct BoxedError(Box<dyn Error + Send + Sync>);

impl fmt::Debug for BoxedError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

fn main() {
    let w = BoxedError(Box::new(Boom));
    println!("{:?}", w);
}
