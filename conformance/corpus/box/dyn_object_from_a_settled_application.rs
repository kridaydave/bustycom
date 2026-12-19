// kind = "pass"
// stdout = "object inner\n"
// exit = 0
//
// A generic function's body coerces `Box<ErrorImpl<E>>` to a `Box<dyn Error +
// Send + Sync>`, and the function is instantiated nowhere but by taking its
// address at `object_boxed::<BoxedError>` — which is anyhow's `ErrorVTable`,
// where `object_boxed` is a field among four other function pointers.
//
// The coercion was refused with `the trait bound `ErrorImpl<BoxedError>: Error`
// is not satisfied: `ErrorImpl<BoxedError>` needs an `impl Error` before it can
// be a `dyn Error``, and both halves of that sentence were wrong. The obligation
// *was* satisfied — `impl<E: Error> Error for ErrorImpl<E>` matched at
// `BoxedError`, whose own `impl Error` is in another module — so the sentence
// asked about a type the build had, not about one it lacked.
//
// What it lacked was a table for how the type arrived: the pointee reached the
// coercion as the *application* `ErrorImpl<BoxedError>`, the resolver's row for a
// generic body whose argument was open when the body was parsed and settled by the
// instantiation after it. A table is built from a settled instantiation, and every
// other reader of a type in this build settles an application first — the checker
// where it settles a value's type, the finaliser where it builds the table — so
// the coercion now settles it too, before it asks whether a table exists at all.
//
// The program is the shape, not a sketch of it: the pointer is a real
// `Box::into_raw` of the concrete instantiation, the coercion runs in the callee,
// and the object is printed through the table the coercion built. An open
// parameter is still refused — `errors/dyn_object_of_an_open_application.rs` is
// that half, and it refuses on this build and on the one before it.
// ---
use std::error::Error;
use std::fmt;

struct ErrorImpl<E = ()>(E);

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

struct BoxedError(Box<dyn Error + Send + Sync>);

impl fmt::Debug for BoxedError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "boxed")
    }
}

impl fmt::Display for BoxedError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl Error for BoxedError {}

struct Inner;

impl fmt::Debug for Inner {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "inner")
    }
}

impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "inner")
    }
}

impl Error for Inner {}

struct Own<T> {
    ptr: *mut T,
}

impl<T> Own<T> {
    unsafe fn boxed(self) -> Box<T> {
        unsafe { Box::from_raw(self.ptr) }
    }
}

unsafe fn object_boxed<E>(e: Own<ErrorImpl<E>>) -> Box<dyn Error + Send + Sync + 'static>
where
    E: Error + Send + Sync + 'static,
{
    unsafe { e.boxed() }
}

fn main() {
    let f: unsafe fn(Own<ErrorImpl<BoxedError>>) -> Box<dyn Error + Send + Sync + 'static> = object_boxed::<BoxedError>;
    let inner: Box<dyn Error + Send + Sync + 'static> = Box::new(Inner);
    let own = Own { ptr: Box::into_raw(Box::new(ErrorImpl(BoxedError(inner)))) };
    let object = unsafe { f(own) };
    println!("object {}", object);
}
