// kind = "error"
// code = "E0277"
//
// `Error::source(&self.0)` with `self.0: Box<dyn Error + Send + Sync>`: rustc
// refuses it, and the build keeps refusing it. The `Box` forwards the formatter
// traits to its pointee (`impl<T: ?Sized + Debug> Debug for Box<T>`) and does not
// forward `Error`: `impl<T: Error> Error for Box<T>` wants `T: Sized`, and
// `dyn Error` is not. The method spelling `self.0.source()` compiles under rustc —
// it derefs to the object and dispatches through the table — which
// `items/box_dyn_error_source.rs` pins; only the UFCS form asks for the box itself.
//
// This case is the boundary of the forwarding rule beside it, which is written for
// the formatter traits alone: a rule that forwarded every trait would accept this
// program.
// ---
use std::error::Error;

#[derive(Debug)]
struct Boom;

impl std::fmt::Display for Boom {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "boom")
    }
}

impl Error for Boom {}

struct W(Box<dyn Error + Send + Sync>);

impl W {
    fn src(&self) -> Option<&(dyn Error + 'static)> {
        Error::source(&self.0)
    }
}

fn main() {
    let w = W(Box::new(Boom));
    println!("src none {}", w.src().is_none());
}
