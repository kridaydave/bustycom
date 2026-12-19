// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A `?Sized` wrapper's `Box<T>` comes back from a generic body whose argument is
// an *application*: `Own<Wrap<ManuallyDrop<E>>>` is the instance a turbofish
// built (`anyhow-1.0.105/src/ptr.rs:39-46`, reached from `error.rs:749`
// `e.cast::<ErrorImpl<ManuallyDrop<E>>>()`), and the body's own substitution had
// arrived at `ErrorImpl<ManuallyDrop<App>>` while the return position named
// `ErrorImpl<ManuallyDrop<Adt>>`. One type, two store rows — so `Box` of it was
// two pointee rows, and the pair was answered `mismatched types: expected
// `Box<ErrorImpl>`, found `Box<ErrorImpl>``.
//
// An application is the instance it names once its arguments are in hand, which
// is what the checker's own `(Adt, App)` arm already knew; what it did not admit
// was an argument that is still an application, so the guard short-circuited
// before the walk that would have turned one row into the other. It admits one
// now, and the instance is reached.
// ---
use std::mem::ManuallyDrop;
use std::ptr::NonNull;

struct Own<T: ?Sized> {
    ptr: NonNull<T>,
}

impl<T: ?Sized> Own<T> {
    unsafe fn boxed(self) -> Box<T> {
        unsafe { Box::from_raw(self.ptr.as_ptr()) }
    }
}

struct Wrap<E> {
    v: E,
}

unsafe fn take<E>(o: Own<Wrap<ManuallyDrop<E>>>) -> Box<Wrap<ManuallyDrop<E>>> {
    unsafe { o.boxed() }
}

fn main() {
    let value = Box::new(Wrap { v: ManuallyDrop::new(7u32) });
    let own = Own { ptr: unsafe { NonNull::new_unchecked(Box::into_raw(value)) } };
    let back = unsafe { take::<u32>(own) };
    println!("{}", *back.v);
}
