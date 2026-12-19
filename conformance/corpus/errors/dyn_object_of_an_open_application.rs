// kind = "error"
// code = "E0277"
// ---
// The other half of `box/dyn_object_from_a_settled_application.rs`: a coercion
// to a `dyn` object over an application whose argument is still the function's
// own open parameter is a type no table can be built over, and rustc refuses it
// (`the trait bound `E: std::error::Error` is not satisfied`).
//
// This is the guard the settled-application reading must not remove: settling the
// application is what makes the instantiation reachable, and an argument that
// cannot be settled has to keep refusing. It refuses on this build and on the one
// before it.
use std::error::Error;
use std::fmt;

struct ErrorImpl<E>(E);

impl<E: Error> fmt::Debug for ErrorImpl<E> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl<E: Error> fmt::Display for ErrorImpl<E> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl<E: Error> Error for ErrorImpl<E> {}

fn object_boxed<E>(e: Box<ErrorImpl<E>>) -> Box<dyn Error + Send + Sync + 'static> {
    e
}

fn main() {
    let _ = object_boxed::<i64>;
    println!("ok");
}
